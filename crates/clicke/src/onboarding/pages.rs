//! The welcome guide's pages, in order: welcome, the permission (only when it was missing when
//! the guide opened), the capture shortcut, the notch, the editor's style, its tabs, and a first
//! capture. Port of `OnboardingView.pages`, `IslandOnboarding.swift` and `StudioOnboarding.swift`.

use rune::Icon;

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::{glyphs, hotkey_label};

/// Where a page's scene sits on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// The whole stage.
    Screen,
    /// A window of this aspect ratio, centered with a margin.
    Window(f32),
    /// A small glass card.
    Card,
}

/// What a page shows on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scene {
    /// A landscape, with a video of the top of the screen; `pill` shows the shortcut's keys.
    Screen { video: Option<&'static str>, pill: bool },
    /// System Settings' Screen Recording switch for Clické.
    Permission,
    /// A video of the editor, `still` the frame shown when motion is reduced.
    Video { name: &'static str, still: f64 },
    /// The capture shortcut's keys, pressed as the user presses them.
    LiveKeys,
}

/// A page's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Continue,
    GetStarted,
    OpenSystemSettings,
    NotNow,
    ChangeShortcuts,
    CaptureArea,
    Later,
}

impl Action {
    pub fn title(self) -> String {
        tr(match self {
            Action::Continue => "Continue",
            Action::GetStarted => "Get Started",
            Action::OpenSystemSettings => "Open System Settings",
            Action::NotNow => "Not Now",
            Action::ChangeShortcuts => "Change Shortcuts…",
            Action::CaptureArea => "Capture Area",
            Action::Later => "Later",
        })
    }
}

pub struct Page {
    pub id: &'static str,
    pub title: String,
    pub message: String,
    pub layout: Layout,
    pub scene: Scene,
    /// The list under the message.
    pub points: Vec<(&'static Icon, String)>,
    pub primary: Action,
    pub secondary: Option<Action>,
}

impl Page {
    fn new(id: &'static str, title: String, message: String, scene: Scene) -> Page {
        Page { id, title, message, layout: Layout::Screen, scene, points: Vec::new(), primary: Action::Continue, secondary: None }
    }
}

/// The pages for the current state.
pub fn pages(s: &Clicke) -> Vec<Page> {
    let o = &s.onboarding;
    let shortcut = s.settings.area_hotkey;
    let mut pages = Vec::with_capacity(7);

    let mut welcome = Page::new(
        "welcome",
        tr("Welcome to Clické"),
        tr("Capture anything, make it beautiful and share it in seconds."),
        Scene::Screen { video: None, pill: false },
    );
    welcome.points = vec![
        (&glyphs::CAMERA_VIEWFINDER, tr("Capture any part of your screen with one shortcut.")),
        (&glyphs::PAINTBRUSH, tr("Make it look great with a background and a frame.")),
        (&glyphs::SHARE, tr("Find it in the notch and drag it into any app.")),
    ];
    welcome.primary = Action::GetStarted;
    pages.push(welcome);

    if o.asks_permission {
        let granted = o.granted;
        let mut permission = Page::new(
            "permission",
            tr(if granted { "You’re All Set" } else { "One Permission" }),
            tr(if granted {
                "Clické can now capture your screen."
            } else {
                "Turn on Clické in System Settings so it can capture your screen. macOS may ask you to quit and reopen it."
            }),
            Scene::Permission,
        );
        if !granted {
            permission.primary = Action::OpenSystemSettings;
            permission.secondary = Some(Action::NotNow);
        }
        pages.push(permission);
    }

    let mut capture = Page::new(
        "capture",
        tr("Capture in One Shortcut"),
        match shortcut {
            Some(h) => trf("Press %@ and select an area. The capture goes straight to the top of your screen.", &[&hotkey_label(h)]),
            None => tr("Choose Capture Area in the menu bar and select an area. The capture goes straight to the top of your screen."),
        },
        Scene::Screen { video: Some("onboarding-capture"), pill: true },
    );
    capture.secondary = Some(Action::ChangeShortcuts);
    pages.push(capture);

    // Clické in the notch (`ProIsland.onboardingPages`, placed after the capture).
    let notch = o.has_notch;
    let mut island = Page::new(
        "pro.island",
        tr(if notch { "Everything in the Notch" } else { "Everything at the Top of the Screen" }),
        tr(if notch {
            "Point at the notch: it captures, and keeps your last captures."
        } else {
            "Point at the top of the screen: it captures, and keeps your last captures."
        }),
        Scene::Screen { video: Some("onboarding-notch"), pill: false },
    );
    island.points = vec![
        (&glyphs::RECT_DASHED, tr("Area: the part of the screen you select.")),
        (&glyphs::MACWINDOW, tr("Window: one window, on its own.")),
        (&glyphs::DISPLAY, tr("Full Screen: your whole display.")),
        (&glyphs::TEXT_VIEWFINDER, tr("Text: copies the words in an area.")),
        (&glyphs::SCROLL_TEXT, tr("Scrolling: a whole page, top to bottom.")),
        (&glyphs::SQUARE_STACK, tr("Below: your last captures, to drag into any app.")),
    ];
    pages.push(island);

    let mut style = Page::new(
        "style",
        tr("Make It Beautiful"),
        tr("A background, a frame, a shadow: pick them in the editor and see the result as you go."),
        Scene::Video { name: "onboarding-editor", still: 5.0 },
    );
    style.layout = Layout::Window(1230.0 / 818.0);
    pages.push(style);

    // The editor's tabs (`StudioOnboarding.page`, placed after the editor).
    let mut tabs = Page::new(
        "pro.editorTabs",
        tr("Annotate, Redact, Crop"),
        tr("Each tab at the top of the editor does one job."),
        Scene::Video { name: "onboarding-tabs", still: 7.5 },
    );
    tabs.layout = Layout::Window(1230.0 / 990.0);
    tabs.points = vec![
        (&glyphs::PENCIL_TIP, tr("Annotate: arrows, shapes, text and highlights.")),
        (&glyphs::EYE_SLASH, tr("Redact: finds emails, card numbers and keys, and hides them.")),
        (&glyphs::CROP, tr("Crop: free, or to a ratio.")),
        (&glyphs::TEXT_VIEWFINDER, tr("Text: select the words in the image and copy them.")),
    ];
    pages.push(tabs);

    let mut first = Page::new(
        "firstCapture",
        tr("Your Turn"),
        match shortcut {
            Some(h) => trf("Press %@ in any app, or click Capture Area. It opens in the editor, with a quick tour.", &[&hotkey_label(h)]),
            None => tr("Click Capture Area, then select an area. It opens in the editor, with a quick tour."),
        },
        Scene::LiveKeys,
    );
    first.primary = Action::CaptureArea;
    first.secondary = Some(Action::Later);
    pages.push(first);
    pages
}
