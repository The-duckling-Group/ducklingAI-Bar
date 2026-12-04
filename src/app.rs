use crate::ipc::{self, IpcCommand};
use crate::markdown;
use crate::models::{
    ChatMessage, Exchange, InstallEvent, LocalBarPreferences, ServiceState, StreamEvent,
    MODEL_DISPLAY_NAME, MODEL_PARAMS_LABEL,
};
use crate::service::{self, DucklingAiClient, ProbeResult};
use crate::theme::{self, ColorSchemeMode, Palette, StatusKind};
use iced::font::{Font, Weight};
use iced::keyboard;
use iced::keyboard::key::Named;
use iced::widget::{
    button, column, container, progress_bar, row, scrollable, text, text_input, Space,
};
use iced::{window, Alignment, Element, Length, Size, Subscription, Task, Theme};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

pub const BAR_WIDTH: f32 = 680.0;
pub const COMPACT_HEIGHT: f32 = 168.0;
pub const EXPANDED_HEIGHT: f32 = 540.0;
pub const SETUP_HEIGHT: f32 = 420.0;

#[derive(Debug, Clone)]
pub enum Message {
    // Lifecycle & Window
    WindowOpened(window::Id),
    ColorSchemeDetected(ColorSchemeMode),
    ToggleColorScheme,
    StartDrag,
    CloseOrHide,
    IpcReceived(IpcCommand),

    // Service & Model Readiness
    ProbeService,
    ProbeCompleted(ProbeResult),
    StartInstallModel,
    InstallEventReceived(InstallEvent),
    DismissWithoutAi,
    InstallLaterReopen,

    // Core AI Interaction
    InputChanged(String),
    SubmitPrompt,
    StreamEventReceived(StreamEvent),
    Regenerate,
    ClearConversation,
    CopyResponse,
    CopyCodeBlock(usize, String),
    ClearCopyFeedback,

    // Keyboard
    KeyPressed(keyboard::Key, keyboard::Modifiers),
}

pub struct DucklingAiBar {
    window_id: Option<window::Id>,
    visible: bool,
    daemon_mode: bool,
    color_scheme: ColorSchemeMode,
    prefs: LocalBarPreferences,
    client: Result<DucklingAiClient, String>,
    service_state: ServiceState,
    resource_warning: Option<String>,

    // In-memory only: never persisted to disk
    input: String,
    input_id: text_input::Id,
    exchanges: Vec<Exchange>,
    copied_response: bool,
    copied_code_block: Option<usize>,

    // Async event channels bridged into Iced subscriptions
    stream_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<StreamEvent>>>>,
    install_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<InstallEvent>>>>,
    ipc_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<IpcCommand>>>>,
}

impl DucklingAiBar {
    pub fn new(daemon_mode: bool) -> (Self, Task<Message>) {
        let prefs = service::load_preferences();
        let client = DucklingAiClient::new();
        let (ipc_tx, ipc_rx) = mpsc::unbounded_channel();

        tokio::spawn(async move {
            ipc::start_ipc_server(ipc_tx).await;
        });

        let initial_state = match &client {
            Ok(_) => ServiceState::Checking,
            Err(err) => ServiceState::Unavailable {
                reason: err.clone(),
            },
        };

        let app = Self {
            window_id: None,
            visible: !daemon_mode,
            daemon_mode,
            color_scheme: ColorSchemeMode::Dark,
            prefs,
            client,
            service_state: initial_state,
            resource_warning: None,
            input: String::new(),
            input_id: text_input::Id::new("ducklingai-prompt-input"),
            exchanges: Vec::new(),
            copied_response: false,
            copied_code_block: None,
            stream_rx: Arc::new(Mutex::new(None)),
            install_rx: Arc::new(Mutex::new(None)),
            ipc_rx: Arc::new(Mutex::new(Some(ipc_rx))),
        };

        let startup = Task::batch([
            window::get_latest().map(|opt| {
                if let Some(id) = opt {
                    Message::WindowOpened(id)
                } else {
                    Message::ProbeService
                }
            }),
            Task::perform(theme::detect_color_scheme(), Message::ColorSchemeDetected),
            Task::perform(async {}, |_| Message::ProbeService),
        ]);

        (app, startup)
    }

    pub fn title(&self) -> String {
        "ducklingAI Bar".to_string()
    }

    pub fn theme(&self) -> Theme {
        theme::iced_theme(self.color_scheme)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let keys = keyboard::on_key_press(|key, modifiers| Some(Message::KeyPressed(key, modifiers)));

        let ipc_rx = self.ipc_rx.clone();
        let ipc_sub = iced::Subscription::run_with_id(
            "ipc-listener",
            iced::stream::channel(16, move |mut output| async move {
                let rx = ipc_rx.lock().ok().and_then(|mut g| g.take());
                let Some(mut rx) = rx else {
                    std::future::pending::<()>().await;
                    return;
                };
                while let Some(cmd) = rx.recv().await {
                    let _ = output.try_send(Message::IpcReceived(cmd));
                }
            }),
        );

        let mut subs = vec![keys, ipc_sub];

        if self.is_streaming() {
            let stream_rx = self.stream_rx.clone();
            subs.push(iced::Subscription::run_with_id(
                "ai-stream",
                iced::stream::channel(64, move |mut output| async move {
                    loop {
                        let maybe_rx = stream_rx.lock().ok().and_then(|mut g| g.take());
                        if let Some(mut rx) = maybe_rx {
                            while let Some(ev) = rx.recv().await {
                                let is_end = matches!(ev, StreamEvent::Done | StreamEvent::Error(_));
                                let _ = output.try_send(Message::StreamEventReceived(ev));
                                if is_end {
                                    break;
                                }
                            }
                        } else {
                            tokio::time::sleep(Duration::from_millis(40)).await;
                        }
                    }
                }),
            ));
        }

        if matches!(self.service_state, ServiceState::Installing { .. }) {
            let install_rx = self.install_rx.clone();
            subs.push(iced::Subscription::run_with_id(
                "model-install",
                iced::stream::channel(32, move |mut output| async move {
                    loop {
                        let maybe_rx = install_rx.lock().ok().and_then(|mut g| g.take());
                        if let Some(mut rx) = maybe_rx {
                            while let Some(ev) = rx.recv().await {
                                let is_end =
                                    matches!(ev, InstallEvent::Completed | InstallEvent::Failed(_));
                                let _ = output.try_send(Message::InstallEventReceived(ev));
                                if is_end {
                                    break;
                                }
                            }
                        } else {
                            tokio::time::sleep(Duration::from_millis(60)).await;
                        }
                    }
                }),
            ));
        }

        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened(id) => {
                self.window_id = Some(id);
                let mut tasks = vec![self.sync_window_size()];
                if self.visible {
                    tasks.push(window::gain_focus(id));
                    tasks.push(text_input::focus(self.input_id.clone()));
                } else {
                    tasks.push(window::change_mode(id, window::Mode::Hidden));
                }
                Task::batch(tasks)
            }
            Message::ColorSchemeDetected(mode) => {
                self.color_scheme = mode;
                Task::none()
            }
            Message::ToggleColorScheme => {
                self.color_scheme = self.color_scheme.toggle();
                Task::none()
            }
            Message::StartDrag => {
                if let Some(id) = self.window_id {
                    window::drag(id)
                } else {
                    Task::none()
                }
            }
            Message::CloseOrHide => self.hide_or_exit(),
            Message::IpcReceived(cmd) => match cmd {
                IpcCommand::Toggle => {
                    if self.visible {
                        self.hide_or_exit()
                    } else {
                        self.show_window()
                    }
                }
                IpcCommand::Show => self.show_window(),
                IpcCommand::Hide => self.hide_or_exit(),
            },
            Message::ProbeService => {
                let Ok(client) = self.client.clone() else {
                    return Task::none();
                };
                self.service_state = ServiceState::Checking;
                Task::batch([
                    self.sync_window_size(),
                    Task::perform(async move { client.probe().await }, Message::ProbeCompleted),
                ])
            }
            Message::ProbeCompleted(result) => {
                match result {
                    ProbeResult::Ready { resource_warning } => {
                        self.service_state = ServiceState::Ready;
                        self.resource_warning = resource_warning;
                        if !self.prefs.first_launch_seen {
                            self.prefs.first_launch_seen = true;
                            service::save_preferences(&self.prefs);
                        }
                        return Task::batch([
                            self.sync_window_size(),
                            text_input::focus(self.input_id.clone()),
                        ]);
                    }
                    ProbeResult::LoadingModel => {
                        self.service_state = ServiceState::LoadingModel;
                    }
                    ProbeResult::ModelNotInstalled => {
                        let first_launch = !self.prefs.first_launch_seen;
                        self.service_state = ServiceState::SetupRequired { first_launch };
                    }
                    ProbeResult::ServiceUnavailable(reason) => {
                        self.service_state = ServiceState::Unavailable { reason };
                    }
                }
                self.sync_window_size()
            }
            Message::StartInstallModel => {
                let Ok(client) = self.client.clone() else {
                    return Task::none();
                };
                self.prefs.first_launch_seen = true;
                service::save_preferences(&self.prefs);

                let (tx, rx) = mpsc::unbounded_channel();
                if let Ok(mut guard) = self.install_rx.lock() {
                    *guard = Some(rx);
                }
                self.service_state = ServiceState::Installing {
                    stage: format!("Starting {} download...", MODEL_DISPLAY_NAME),
                    progress: Some(0.02),
                };

                tokio::spawn(async move {
                    client.install_max_1_small(tx).await;
                });

                self.sync_window_size()
            }
            Message::InstallEventReceived(ev) => match ev {
                InstallEvent::Progress { stage, progress } => {
                    self.service_state = ServiceState::Installing { stage, progress };
                    Task::none()
                }
                InstallEvent::Completed => {
                    self.service_state = ServiceState::Ready;
                    Task::batch([
                        self.sync_window_size(),
                        text_input::focus(self.input_id.clone()),
                    ])
                }
                InstallEvent::Failed(reason) => {
                    self.service_state = ServiceState::Unavailable {
                        reason: format!("Model installation failed: {reason}"),
                    };
                    self.sync_window_size()
                }
            },
            Message::DismissWithoutAi => {
                self.prefs.first_launch_seen = true;
                service::save_preferences(&self.prefs);
                self.service_state = ServiceState::DismissedWithoutAi;
                self.hide_or_exit()
            }
            Message::InstallLaterReopen => {
                self.service_state = ServiceState::SetupRequired {
                    first_launch: false,
                };
                self.sync_window_size()
            }
            Message::InputChanged(val) => {
                self.input = val;
                Task::none()
            }
            Message::SubmitPrompt => {
                // Enforce: never allow AI requests without a ready local model
                if self.service_state != ServiceState::Ready || self.is_streaming() {
                    return Task::none();
                }
                let prompt = self.input.trim().to_string();
                if prompt.is_empty() {
                    return Task::none();
                }
                self.input.clear();
                self.start_generation(prompt)
            }
            Message::StreamEventReceived(ev) => {
                if let Some(last) = self.exchanges.last_mut() {
                    match ev {
                        StreamEvent::Delta(chunk) => {
                            last.response.push_str(&chunk);
                        }
                        StreamEvent::Done => {
                            last.streaming = false;
                        }
                        StreamEvent::Error(err) => {
                            last.streaming = false;
                            last.error = Some(err);
                        }
                    }
                }
                Task::none()
            }
            Message::Regenerate => {
                if self.service_state != ServiceState::Ready || self.is_streaming() {
                    return Task::none();
                }
                let Some(last_prompt) = self.exchanges.pop().map(|e| e.prompt) else {
                    return Task::none();
                };
                self.start_generation(last_prompt)
            }
            Message::ClearConversation => {
                if self.is_streaming() {
                    return Task::none();
                }
                self.exchanges.clear();
                self.copied_response = false;
                self.copied_code_block = None;
                Task::batch([
                    self.sync_window_size(),
                    text_input::focus(self.input_id.clone()),
                ])
            }
            Message::CopyResponse => {
                if let Some(last) = self.exchanges.last() {
                    if !last.response.is_empty() {
                        self.copied_response = true;
                        let content = last.response.clone();
                        return Task::batch([
                            iced::clipboard::write(content),
                            Task::perform(
                                async {
                                    tokio::time::sleep(Duration::from_secs(2)).await;
                                },
                                |_| Message::ClearCopyFeedback,
                            ),
                        ]);
                    }
                }
                Task::none()
            }
            Message::CopyCodeBlock(idx, code) => {
                self.copied_code_block = Some(idx);
                Task::batch([
                    iced::clipboard::write(code),
                    Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        },
                        |_| Message::ClearCopyFeedback,
                    ),
                ])
            }
            Message::ClearCopyFeedback => {
                self.copied_response = false;
                self.copied_code_block = None;
                Task::none()
            }
            Message::KeyPressed(key, modifiers) => {
                match key {
                    keyboard::Key::Named(Named::Escape) => return self.hide_or_exit(),
                    // Fallback in-app Alt+Space toggle when OS global shortcut isn't intercepting
                    keyboard::Key::Named(Named::Space) if modifiers.alt() => {
                        return if self.visible {
                            self.hide_or_exit()
                        } else {
                            self.show_window()
                        };
                    }
                    keyboard::Key::Character(ref c)
                        if modifiers.control() && c.eq_ignore_ascii_case("l") =>
                    {
                        return self.update(Message::ClearConversation);
                    }
                    keyboard::Key::Character(ref c)
                        if modifiers.control() && c.eq_ignore_ascii_case("r") =>
                    {
                        return self.update(Message::Regenerate);
                    }
                    keyboard::Key::Character(ref c)
                        if modifiers.control()
                            && modifiers.shift()
                            && c.eq_ignore_ascii_case("c") =>
                    {
                        return self.update(Message::CopyResponse);
                    }
                    _ => {}
                }
                Task::none()
            }
        }
    }

    fn start_generation(&mut self, prompt: String) -> Task<Message> {
        let Ok(client) = self.client.clone() else {
            return Task::none();
        };

        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.exchanges.len() * 2 + 1);
        for ex in &self.exchanges {
            messages.push(ChatMessage {
                role: "user".to_string(),
                content: ex.prompt.clone(),
            });
            if !ex.response.is_empty() {
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: ex.response.clone(),
                });
            }
        }
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: prompt.clone(),
        });

        self.exchanges.push(Exchange {
            prompt,
            response: String::new(),
            streaming: true,
            error: None,
        });
        self.copied_response = false;
        self.copied_code_block = None;

        let (tx, rx) = mpsc::unbounded_channel();
        if let Ok(mut guard) = self.stream_rx.lock() {
            *guard = Some(rx);
        }

        tokio::spawn(async move {
            client.stream_chat(messages, tx).await;
        });

        self.sync_window_size()
    }

    fn is_streaming(&self) -> bool {
        self.exchanges.last().is_some_and(|e| e.streaming)
    }

    fn show_window(&mut self) -> Task<Message> {
        self.visible = true;
        let mut tasks = vec![self.sync_window_size()];
        if let Some(id) = self.window_id {
            tasks.push(window::change_mode(id, window::Mode::Windowed));
            tasks.push(window::gain_focus(id));
        }
        if self.service_state == ServiceState::Ready {
            tasks.push(text_input::focus(self.input_id.clone()));
        } else {
            tasks.push(Task::perform(async {}, |_| Message::ProbeService));
        }
        Task::batch(tasks)
    }

    fn hide_or_exit(&mut self) -> Task<Message> {
        if self.daemon_mode {
            self.visible = false;
            if let Some(id) = self.window_id {
                return window::change_mode(id, window::Mode::Hidden);
            }
            Task::none()
        } else {
            iced::exit()
        }
    }

    fn desired_height(&self) -> f32 {
        match &self.service_state {
            ServiceState::Ready => {
                if self.exchanges.is_empty() {
                    COMPACT_HEIGHT
                } else {
                    EXPANDED_HEIGHT
                }
            }
            ServiceState::SetupRequired { .. }
            | ServiceState::Installing { .. }
            | ServiceState::Unavailable { .. }
            | ServiceState::DismissedWithoutAi => SETUP_HEIGHT,
            ServiceState::Checking | ServiceState::LoadingModel => 240.0,
        }
    }

    fn sync_window_size(&self) -> Task<Message> {
        if let Some(id) = self.window_id {
            window::resize(id, Size::new(BAR_WIDTH, self.desired_height()))
        } else {
            Task::none()
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let mode = self.color_scheme;
        let p = Palette::for_mode(mode);

        let header = self.view_header(p);
        let divider = container(Space::new(Length::Fill, 1))
            .width(Length::Fill)
            .style(theme::hairline_divider(mode));

        let body: Element<'_, Message> = match &self.service_state {
            ServiceState::Checking => self.view_status_card(
                p,
                "Connecting to ducklingAI Services",
                "Checking local service availability and Max-1-Small readiness…",
                None,
            ),
            ServiceState::LoadingModel => self.view_status_card(
                p,
                "Loading Max-1-Small",
                "Warming up the local 4B model in ducklingAI Services…",
                Some(button(text("Recheck").size(13)).style(theme::secondary_button(mode)).padding([7, 14]).on_press(Message::ProbeService).into()),
            ),
            ServiceState::Unavailable { reason } => self.view_unavailable(p, reason),
            ServiceState::SetupRequired { first_launch } => self.view_setup(p, *first_launch),
            ServiceState::Installing { stage, progress } => {
                self.view_installing(p, stage, *progress)
            }
            ServiceState::DismissedWithoutAi => self.view_dismissed(p),
            ServiceState::Ready => self.view_ready(p),
        };

        let footer = self.view_footer(p);

        let shell = container(
            column![header, divider, body, footer]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::floating_shell(mode));

        container(shell)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(2)
            .into()
    }

    fn view_header(&self, p: Palette) -> Element<'_, Message> {
        let mode = self.color_scheme;
        let (status_label, status_kind) = match &self.service_state {
            ServiceState::Ready => {
                if self.is_streaming() {
                    ("Max-1-Small · Generating", StatusKind::Loading)
                } else {
                    ("Max-1-Small · Ready", StatusKind::Ready)
                }
            }
            ServiceState::Checking => ("Checking Service…", StatusKind::Loading),
            ServiceState::LoadingModel => ("Loading Model…", StatusKind::Loading),
            ServiceState::Installing { .. } => ("Installing Max-1-Small…", StatusKind::Loading),
            ServiceState::SetupRequired { .. } | ServiceState::DismissedWithoutAi => {
                ("Model Not Installed", StatusKind::Warning)
            }
            ServiceState::Unavailable { .. } => ("Service Offline", StatusKind::Error),
        };

        let status_dot_color = match status_kind {
            StatusKind::Ready => p.success,
            StatusKind::Loading => p.secondary_accent,
            StatusKind::Warning => p.warning,
            StatusKind::Error => p.danger,
        };

        let status_badge = container(
            row![
                text("●").size(9).color(status_dot_color),
                text(status_label).size(11.5).color(p.text_secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(theme::status_pill(mode, status_kind));

        let theme_label = if mode.is_dark() { "Light" } else { "Dark" };

        let drag_area = button(
            row![
                text("ducklingAI")
                    .size(13.5)
                    .font(Font {
                        weight: Weight::Bold,
                        ..Font::DEFAULT
                    })
                    .color(p.accent),
                text("Bar").size(13.5).color(p.text_primary),
                Space::with_width(8),
                status_badge,
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([4, 2])
        .style(theme::ghost_button(mode))
        .on_press(Message::StartDrag);

        let right_controls = row![
            button(text(theme_label).size(11.5))
                .padding([4, 10])
                .style(theme::ghost_button(mode))
                .on_press(Message::ToggleColorScheme),
            button(text("Esc").size(11.5))
                .padding([4, 10])
                .style(theme::ghost_button(mode))
                .on_press(Message::CloseOrHide),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        container(
            row![drag_area, Space::with_width(Length::Fill), right_controls]
                .align_y(Alignment::Center),
        )
        .padding([10, 16])
        .width(Length::Fill)
        .into()
    }

    fn view_ready(&self, p: Palette) -> Element<'_, Message> {
        let mode = self.color_scheme;
        let streaming = self.is_streaming();

        let input_widget = text_input("Ask ducklingAI anything…", &self.input)
            .id(self.input_id.clone())
            .on_input(Message::InputChanged)
            .on_submit(Message::SubmitPrompt)
            .padding([11, 14])
            .size(14.5)
            .style(theme::command_input(mode))
            .width(Length::Fill);

        let submit_btn = if streaming {
            button(text("Thinking…").size(12.5))
                .padding([10, 14])
                .style(theme::secondary_button(mode))
        } else {
            let mut btn = button(text("Ask ↵").size(12.5))
                .padding([10, 14])
                .style(theme::primary_button(mode));
            if !self.input.trim().is_empty() {
                btn = btn.on_press(Message::SubmitPrompt);
            }
            btn
        };

        let mut content = column![
            row![input_widget, submit_btn]
                .spacing(10)
                .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Length::Fill);

        if let Some(warn) = &self.resource_warning {
            content = content.push(
                container(text(warn).size(12).color(p.warning))
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::surface_card(mode)),
            );
        }

        if let Some(latest) = self.exchanges.last() {
            let prompt_header = container(
                row![
                    text("You").size(11.5).color(p.accent).font(Font {
                        weight: Weight::Semibold,
                        ..Font::DEFAULT
                    }),
                    text(&latest.prompt).size(13).color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(theme::prompt_pill(mode));

            let response_body: Element<'_, Message> = if let Some(err) = &latest.error {
                container(
                    column![
                        text("Request failed").size(13).color(p.danger).font(Font {
                            weight: Weight::Semibold,
                            ..Font::DEFAULT
                        }),
                        text(err).size(12.5).color(p.text_secondary),
                    ]
                    .spacing(4),
                )
                .padding(12)
                .width(Length::Fill)
                .style(theme::banner_error(mode))
                .into()
            } else if latest.response.is_empty() && latest.streaming {
                text("Generating local response…")
                    .size(13)
                    .color(p.text_muted)
                    .into()
            } else {
                let mut md_col = column![markdown::render_markdown(
                    &latest.response,
                    mode,
                    self.copied_code_block,
                    Message::CopyCodeBlock,
                )]
                .spacing(6);
                if latest.streaming {
                    md_col = md_col.push(text("▍").size(13).color(p.accent));
                }
                md_col.into()
            };

            let scroll_area = scrollable(
                container(response_body)
                    .padding([4, 4])
                    .width(Length::Fill),
            )
            .height(Length::Fill)
            .style(theme::bar_scrollable(mode));

            let copy_label = if self.copied_response {
                "Copied"
            } else {
                "Copy"
            };

            let mut actions = row![
                button(text(copy_label).size(12))
                    .padding([5, 10])
                    .style(theme::secondary_button(mode))
                    .on_press(Message::CopyResponse),
                Space::with_width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if !streaming {
                actions = actions.push(
                    button(text("Regenerate").size(12))
                        .padding([5, 10])
                        .style(theme::secondary_button(mode))
                        .on_press(Message::Regenerate),
                );
                actions = actions.push(
                    button(text("Clear").size(12))
                        .padding([5, 10])
                        .style(theme::ghost_button(mode))
                        .on_press(Message::ClearConversation),
                );
            }

            content = content
                .push(prompt_header)
                .push(scroll_area)
                .push(actions)
                .height(Length::Fill);
        } else {
            content = content.push(
                row![
                    text("Alt+Space Toggle").size(11.5).color(p.text_muted),
                    text("·").size(11.5).color(p.text_muted),
                    text("Enter Submit").size(11.5).color(p.text_muted),
                    text("·").size(11.5).color(p.text_muted),
                    text("Esc Close").size(11.5).color(p.text_muted),
                ]
                .spacing(8),
            );
        }

        container(content)
            .padding([14, 16])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_setup(&self, p: Palette, first_launch: bool) -> Element<'_, Message> {
        let mode = self.color_scheme;
        let heading = if first_launch {
            "Welcome to ducklingAI Bar"
        } else {
            "Local AI Model Required"
        };

        let intro = if first_launch {
            "ducklingAI Bar runs 100% locally on your device through ducklingAI Services — with no cloud fallback and no telemetry."
        } else {
            "Max-1-Small is not installed yet. ducklingAI Bar does not run AI requests without a working local model."
        };

        let card = container(
            column![
                row![
                    text(MODEL_DISPLAY_NAME)
                        .size(14.5)
                        .font(Font {
                            weight: Weight::Semibold,
                            ..Font::DEFAULT
                        })
                        .color(p.text_primary),
                    Space::with_width(8),
                    container(text(MODEL_PARAMS_LABEL).size(11.5).color(p.secondary_accent))
                        .padding([3, 8])
                        .style(theme::status_pill(mode, StatusKind::Loading)),
                ]
                .align_y(Alignment::Center),
                text("Max-1-Small is an optional 4B local language model managed by ducklingAI Services. Nothing is downloaded without your explicit consent.")
                    .size(13)
                    .color(p.text_secondary),
            ]
            .spacing(8),
        )
        .padding(14)
        .width(Length::Fill)
        .style(theme::surface_card(mode));

        let actions = row![
            button(
                text(format!("Install {MODEL_DISPLAY_NAME}"))
                    .size(13.5)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..Font::DEFAULT
                    }),
            )
            .padding([10, 18])
            .style(theme::primary_button(mode))
            .on_press(Message::StartInstallModel),
            button(text("Use ducklingOS Without AI").size(13))
                .padding([10, 14])
                .style(theme::secondary_button(mode))
                .on_press(Message::DismissWithoutAi),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        container(
            column![
                text(heading)
                    .size(18)
                    .font(Font {
                        weight: Weight::Bold,
                        ..Font::DEFAULT
                    })
                    .color(p.text_primary),
                text(intro).size(13).color(p.text_secondary),
                card,
                text("You can close the Bar now and install Max-1-Small later anytime you open ducklingAI Bar.")
                    .size(12)
                    .color(p.text_muted),
                Space::with_height(4),
                actions,
            ]
            .spacing(12)
            .width(Length::Fill),
        )
        .padding([18, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_installing<'a>(
        &'a self,
        p: Palette,
        stage: &'a str,
        progress: Option<f32>,
    ) -> Element<'a, Message> {
        let mode = self.color_scheme;
        let pct = progress.unwrap_or(0.15);
        let pct_text = progress
            .map(|v| format!("{:.0}%", v * 100.0))
            .unwrap_or_else(|| "In progress".to_string());

        container(
            column![
                text(format!("Installing {MODEL_DISPLAY_NAME}"))
                    .size(17)
                    .font(Font {
                        weight: Weight::Bold,
                        ..Font::DEFAULT
                    })
                    .color(p.text_primary),
                text("ducklingAI Services is downloading and verifying the 4B local model.")
                    .size(13)
                    .color(p.text_secondary),
                container(
                    column![
                        row![
                            text(stage).size(13).color(p.text_primary),
                            Space::with_width(Length::Fill),
                            text(pct_text).size(12.5).color(p.accent),
                        ],
                        progress_bar(0.0..=1.0, pct)
                            .height(8)
                            .style(theme::progress_style(mode)),
                    ]
                    .spacing(10),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::surface_card(mode)),
                text("Your AI. Your Device. Your Privacy.")
                    .size(12)
                    .color(p.text_muted),
            ]
            .spacing(14)
            .width(Length::Fill),
        )
        .padding([20, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_unavailable<'a>(&'a self, p: Palette, reason: &'a str) -> Element<'a, Message> {
        let mode = self.color_scheme;
        let endpoint = self
            .client
            .as_ref()
            .map(|c| c.base_url())
            .unwrap_or("localhost");

        container(
            column![
                text("ducklingAI Services Unavailable")
                    .size(17)
                    .font(Font {
                        weight: Weight::Bold,
                        ..Font::DEFAULT
                    })
                    .color(p.text_primary),
                container(
                    column![
                        text(reason).size(13).color(p.danger),
                        text(format!("Local endpoint: {endpoint}"))
                            .size(11.5)
                            .font(Font::MONOSPACE)
                            .color(p.text_muted),
                    ]
                    .spacing(6),
                )
                .padding(14)
                .width(Length::Fill)
                .style(theme::banner_error(mode)),
                text("Start ducklingAI Services on your device and retry. ducklingAI Bar never falls back to external cloud AI.")
                    .size(12.5)
                    .color(p.text_secondary),
                row![
                    button(text("Retry Connection").size(13))
                        .padding([9, 16])
                        .style(theme::primary_button(mode))
                        .on_press(Message::ProbeService),
                    button(text("Close").size(13))
                        .padding([9, 14])
                        .style(theme::secondary_button(mode))
                        .on_press(Message::CloseOrHide),
                ]
                .spacing(10),
            ]
            .spacing(14)
            .width(Length::Fill),
        )
        .padding([20, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_dismissed(&self, p: Palette) -> Element<'_, Message> {
        let mode = self.color_scheme;
        container(
            column![
                text("ducklingAI Bar is Paused")
                    .size(17)
                    .font(Font {
                        weight: Weight::Bold,
                        ..Font::DEFAULT
                    })
                    .color(p.text_primary),
                text("You chose to use ducklingOS without local AI. You can install Max-1-Small whenever you're ready.")
                    .size(13)
                    .color(p.text_secondary),
                row![
                    button(text(format!("Install {MODEL_DISPLAY_NAME} Now")).size(13))
                        .padding([9, 16])
                        .style(theme::primary_button(mode))
                        .on_press(Message::InstallLaterReopen),
                    button(text("Close").size(13))
                        .padding([9, 14])
                        .style(theme::secondary_button(mode))
                        .on_press(Message::CloseOrHide),
                ]
                .spacing(10),
            ]
            .spacing(14)
            .width(Length::Fill),
        )
        .padding([20, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_status_card<'a>(
        &'a self,
        p: Palette,
        title: &'a str,
        subtitle: &'a str,
        action: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut col = column![
            text(title)
                .size(16)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(p.text_primary),
            text(subtitle).size(13).color(p.text_secondary),
        ]
        .spacing(8);
        if let Some(btn) = action {
            col = col.push(Space::with_height(4)).push(btn);
        }
        container(col)
            .padding([22, 20])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_footer(&self, p: Palette) -> Element<'_, Message> {
        let mode = self.color_scheme;
        column![
            container(Space::new(Length::Fill, 1))
                .width(Length::Fill)
                .style(theme::hairline_divider(mode)),
            container(
                row![
                    text("Your AI. Your Device. Your Privacy.")
                        .size(11.5)
                        .color(p.text_muted),
                    Space::with_width(Length::Fill),
                    text("Local · ducklingAI Services")
                        .size(11.5)
                        .color(p.text_muted),
                ]
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .width(Length::Fill),
        ]
        .into()
    }
}
