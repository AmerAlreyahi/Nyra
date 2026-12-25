// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/icon.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The icon font (a Lucide subset, `assets/lucide/`) and its glyphs by name.
use iced::Font;
use iced::widget::{Text, text};

/// The icon font; registered with the others (`text::FONTS`).
pub const FONT_BYTES: &[u8] = include_bytes!("../assets/lucide/lucide-subset.ttf");
pub const FONT: Font = Font::with_name("lucide");

/// The kit's icons (each joins with its first screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// lucide "x".
    Close,
    /// lucide "download" (an update to get).
    Download,
    /// lucide "check" (done: an update installed).
    Check,
    /// lucide "minus", "square", "copy": a window's minimise, maximise and
    /// restore caption buttons.
    Minimise,
    Maximise,
    Restore,
    /// lucide "arrow-up" and "square": a question's Send and Stop.
    Send,
    Stop,
    /// lucide "type" (text recognition) and "languages" (translation): the
    /// model download card's emblems.
    Text,
    Translate,
    /// lucide "corner-down-left" (the AI field's "AI ↵" badge) and "star"
    /// (About's Star button): bundled, so no system font draws them.
    Enter,
    Star,
    /// lucide "screen-share": the AI field's Include screen.
    Screen,
    /// lucide "pin" (the AI chat stays open), "pin-off" (a pinned chat's
    /// unpin) and "arrow-left" (a drawer's back).
    Pin,
    Unpin,
    Back,
    /// lucide "grip-vertical": a drag-out handle (the Drag chip's dots).
    Grip,
    /// lucide "image" (Snip's size chip: the picture) and "ellipsis" (More).
    Picture,
    More,
    /// lucide "search": a list's search field.
    Search,
    /// lucide "chevron-down" / "chevron-up": a list's opener, closed / open;
    /// "arrow-right": the language pill's source -> target.
    ChevronDown,
    ChevronUp,
    Forward,
    /// lucide "rotate-ccw" (Restart now), "shield" (Windows asks for permission)
    /// and "external-link" (a page in the browser: the release notes, Get it).
    Restart,
    Shield,
    External,
    /// lucide "circle-alert" (the AI error card).
    Alert,
    /// lucide "book-a" (the translate pill's glossary).
    Glossary,
    /// lucide "eye" (the translate pill's Original toggle).
    Eye,
    /// lucide "flag".
    Flag,
    /// lucide "panel-left".
    PanelLeft,
    /// lucide "square".
    Square,
    /// lucide "circle".
    Circle,
    /// lucide "refresh-cw".
    Refresh,
    /// lucide "zap".
    Zap,
    /// lucide "target".
    Target,
    /// lucide "settings".
    Settings,
    /// lucide "palette".
    Palette,
    /// lucide "circle-arrow-out-up-right".
    CircleArrowOut,
    /// lucide "message-circle".
    Chat,
    /// lucide "scissors".
    Scissors,
    /// lucide "audio-lines" (Capture's Audio tab).
    AudioLines,
    /// lucide "maximize-2" (the Settings preview's show bigger).
    Maximize2,
    /// lucide "aperture": Capture (the Settings page, the bar's button).
    Aperture,
    /// lucide "sparkles".
    Sparkles,
    /// lucide "music".
    Music,
    /// lucide "keyboard".
    Keyboard,
    /// lucide "puzzle".
    Puzzle,
    /// lucide "info".
    Info,
    /// lucide "flask-conical".
    Flask,
    /// lucide "pause", "play", "trash-2", "mic", "mic-off", "video", "audio-lines":
    /// the recording bar and the recording thumbnail.
    Pause,
    Play,
    Trash,
    Mic,
    MicOff,
    Video,
    Waveform,
    /// lucide "volume-2" / "volume-x": the recording bar's PC sound toggle.
    Volume2,
    VolumeX,
    /// lucide "plus" (Add a language pair).
    Plus,
    /// lucide "camera" (Snip's pick switch: Picture).
    Camera,
    /// lucide "focus" (Circle to Search: brackets round a small square).
    Focus,
    Globe,
    // Media transport (Lucidra). Never mirrored in RTL (spec §6.2).
    /// lucide "skip-back".
    SkipBack,
    /// lucide "skip-forward".
    SkipForward,
    /// lucide "step-back".
    StepBack,
    /// lucide "step-forward".
    StepForward,
    /// lucide "rewind".
    Rewind,
    /// lucide "fast-forward".
    FastForward,
    /// lucide "rotate-cw".
    RotateCw,
    /// lucide "rotate-ccw".
    RotateCcw,
    /// lucide "volume".
    Volume,
    /// lucide "volume-1".
    Volume1,
    /// lucide "captions".
    Captions,
    /// lucide "captions-off".
    CaptionsOff,
    /// lucide "picture-in-picture-2".
    PictureInPicture,
    /// lucide "maximize".
    Fullscreen,
    /// lucide "minimize".
    ExitFullscreen,
    /// lucide "gauge".
    Gauge,
    /// lucide "repeat".
    Repeat,
    /// lucide "repeat-1".
    Repeat1,
    /// lucide "shuffle".
    Shuffle,
    /// lucide "list-music".
    ListMusic,
    /// lucide "list-video".
    ListVideo,
    /// lucide "bookmark".
    Bookmark,
    /// lucide "heart".
    Heart,
    /// lucide "users" (People).
    Users,
    // Navigation (Lucidra). `directed()` swaps the pair in RTL.
    /// lucide "chevron-left".
    ChevronLeft,
    /// lucide "chevron-right".
    ChevronRight,
    // Viewer and editing (Lucidra).
    /// lucide "zoom-in".
    ZoomIn,
    /// lucide "zoom-out".
    ZoomOut,
    /// lucide "scan".
    Scan,
    /// lucide "flip-horizontal-2".
    FlipHorizontal,
    /// lucide "flip-vertical-2".
    FlipVertical,
    /// lucide "columns-2".
    Columns2,
    /// lucide "grid-2x2".
    Grid2x2,
    /// lucide "link".
    Link,
    /// lucide "presentation".
    Presentation,
    /// lucide "wallpaper".
    Wallpaper,
    /// lucide "crop".
    Crop,
    /// lucide "pencil".
    Pencil,
    /// lucide "undo-2".
    Undo,
    /// lucide "redo-2".
    Redo,
    /// lucide "panel-right".
    PanelRight,
    /// lucide "copy".
    Copy,
    /// lucide "share".
    Share,
    /// lucide "minus".
    Minus,
    // Library and organise (Lucidra).
    /// lucide "images".
    Images,
    /// lucide "film".
    Film,
    /// lucide "folder".
    Folder,
    /// lucide "folder-open".
    FolderOpen,
    /// lucide "folder-plus".
    FolderPlus,
    /// lucide "album".
    Album,
    /// lucide "library".
    Library,
    /// lucide "calendar".
    Calendar,
    /// lucide "clock".
    Clock,
    /// lucide "history".
    History,
    /// lucide "disc-3".
    Disc,
    /// lucide "sliders-horizontal".
    SlidersHorizontal,
    /// lucide "filter (funnel)".
    Filter,
    /// lucide "list-filter".
    ListFilter,
    /// lucide "map-pin".
    MapPin,
    /// lucide "map".
    Map,
    /// lucide "circle-check".
    CircleCheck,
    /// lucide "tag".
    Tag,
    /// lucide "layout-grid".
    LayoutGrid,
    /// lucide "rows-2".
    Rows2,
    /// lucide "list".
    List,
    /// lucide "arrow-up-down".
    ArrowUpDown,
    /// lucide "layers".
    Layers,
    /// lucide "archive".
    Archive,
    /// lucide "image-plus".
    ImagePlus,
    // System, settings and sources (Lucidra).
    /// lucide "hard-drive".
    HardDrive,
    /// lucide "unplug".
    Unplug,
    /// lucide "server".
    Server,
    /// lucide "cloud".
    Cloud,
    /// lucide "cloud-off".
    CloudOff,
    /// lucide "eye-off".
    EyeOff,
    /// lucide "chart-pie".
    ChartPie,
    /// lucide "command".
    Command,
    /// lucide "upload".
    Upload,
    /// lucide "lock".
    Lock,
    /// lucide "house".
    House,
    /// lucide "smartphone".
    Smartphone,
    /// lucide "tv".
    Tv,
    /// lucide "cast".
    Cast,
    /// lucide "clapperboard".
    Clapperboard,
    /// lucide "triangle-alert".
    TriangleAlert,
    /// lucide "hand".
    Hand,
    /// lucide "sun".
    Sun,
    /// lucide "moon".
    Moon,
    /// lucide "monitor".
    Monitor,
    /// lucide "cpu".
    Cpu,
    /// lucide "arrow-up-right".
    ArrowUpRight,
    /// lucide "ruler".
    Ruler,
    /// lucide "eraser".
    Eraser,
    /// lucide "list-start" (context menus).
    ListStart,
    /// lucide "list-plus" (context menus).
    ListPlus,
    /// lucide "file" (context menus).
    File,
    /// lucide "folder-minus" (context menus).
    FolderMinus,
    /// lucide "text-select" (context menus).
    TextSelect,
    /// lucide "clipboard-paste" (context menus).
    ClipboardPaste,
    /// lucide "app-window" (context menus).
    AppWindow,
    /// lucide "code" and "file-text" (Settings › About: Source code, Licence).
    Code,
    FileText,
    /// lucide "activity" (the Activity card's header) and "battery-low" (Saver mode).
    Pulse,
    BatteryLow,
}

impl Icon {
    /// Every icon (the gallery's sheet, the subset check).
    pub const ALL: [Icon; 167] = [
        Icon::Close,
        Icon::Download,
        Icon::Check,
        Icon::Minimise,
        Icon::Maximise,
        Icon::Restore,
        Icon::Send,
        Icon::Stop,
        Icon::Text,
        Icon::Translate,
        Icon::Enter,
        Icon::Star,
        Icon::Screen,
        Icon::Pin,
        Icon::Unpin,
        Icon::Back,
        Icon::Grip,
        Icon::Picture,
        Icon::More,
        Icon::Search,
        Icon::ChevronDown,
        Icon::ChevronUp,
        Icon::Forward,
        Icon::Restart,
        Icon::Shield,
        Icon::External,
        Icon::Alert,
        Icon::Glossary,
        Icon::Eye,
        Icon::Flag,
        Icon::PanelLeft,
        Icon::Square,
        Icon::Circle,
        Icon::Refresh,
        Icon::Zap,
        Icon::Target,
        Icon::Settings,
        Icon::Palette,
        Icon::CircleArrowOut,
        Icon::Chat,
        Icon::Scissors,
        Icon::Aperture,
        Icon::Maximize2,
        Icon::AudioLines,
        Icon::Sparkles,
        Icon::Music,
        Icon::Keyboard,
        Icon::Puzzle,
        Icon::Info,
        Icon::Flask,
        Icon::Pause,
        Icon::Play,
        Icon::Trash,
        Icon::Mic,
        Icon::MicOff,
        Icon::Video,
        Icon::Waveform,
        Icon::Volume2,
        Icon::VolumeX,
        Icon::Plus,
        Icon::Camera,
        Icon::Focus,
        Icon::Globe,
        Icon::SkipBack,
        Icon::SkipForward,
        Icon::StepBack,
        Icon::StepForward,
        Icon::Rewind,
        Icon::FastForward,
        Icon::RotateCw,
        Icon::RotateCcw,
        Icon::Volume,
        Icon::Volume1,
        Icon::Captions,
        Icon::CaptionsOff,
        Icon::PictureInPicture,
        Icon::Fullscreen,
        Icon::ExitFullscreen,
        Icon::Gauge,
        Icon::Repeat,
        Icon::Repeat1,
        Icon::Shuffle,
        Icon::ListMusic,
        Icon::ListVideo,
        Icon::Bookmark,
        Icon::Heart,
        Icon::Users,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ZoomIn,
        Icon::ZoomOut,
        Icon::Scan,
        Icon::FlipHorizontal,
        Icon::FlipVertical,
        Icon::Columns2,
        Icon::Grid2x2,
        Icon::Link,
        Icon::Presentation,
        Icon::Wallpaper,
        Icon::Crop,
        Icon::Pencil,
        Icon::Undo,
        Icon::Redo,
        Icon::PanelRight,
        Icon::Copy,
        Icon::Share,
        Icon::Minus,
        Icon::Images,
        Icon::Film,
        Icon::Folder,
        Icon::FolderOpen,
        Icon::FolderPlus,
        Icon::Album,
        Icon::Library,
        Icon::Calendar,
        Icon::Clock,
        Icon::History,
        Icon::Disc,
        Icon::SlidersHorizontal,
        Icon::Filter,
        Icon::ListFilter,
        Icon::MapPin,
        Icon::Map,
        Icon::CircleCheck,
        Icon::Tag,
        Icon::LayoutGrid,
        Icon::Rows2,
        Icon::List,
        Icon::ArrowUpDown,
        Icon::Layers,
        Icon::Archive,
        Icon::ImagePlus,
        Icon::HardDrive,
        Icon::Unplug,
        Icon::Server,
        Icon::Cloud,
        Icon::CloudOff,
        Icon::EyeOff,
        Icon::ChartPie,
        Icon::Command,
        Icon::Upload,
        Icon::Lock,
        Icon::House,
        Icon::Smartphone,
        Icon::Tv,
        Icon::Cast,
        Icon::Clapperboard,
        Icon::TriangleAlert,
        Icon::Hand,
        Icon::Sun,
        Icon::Moon,
        Icon::Monitor,
        Icon::Cpu,
        Icon::ArrowUpRight,
        Icon::Ruler,
        Icon::Eraser,
        Icon::ListStart,
        Icon::ListPlus,
        Icon::File,
        Icon::FolderMinus,
        Icon::TextSelect,
        Icon::ClipboardPaste,
        Icon::AppWindow,
        Icon::Code,
        Icon::FileText,
        Icon::Pulse,
        Icon::BatteryLow,
    ];

    /// A directional icon as the layout direction reads it: Back and Forward,
    /// ChevronLeft and ChevronRight swap in RTL; icons that don't point stay as
    /// they are (transport glyphs never mirror, spec §6.2).
    pub fn directed(self) -> Icon {
        match (self, super::dir::rtl()) {
            (Icon::Back, true) => Icon::Forward,
            (Icon::Forward, true) => Icon::Back,
            (Icon::ChevronLeft, true) => Icon::ChevronRight,
            (Icon::ChevronRight, true) => Icon::ChevronLeft,
            (icon, _) => icon,
        }
    }

    pub const fn glyph(self) -> char {
        match self {
            Icon::Close => '\u{e1b1}',
            Icon::Download => '\u{e0b6}',
            Icon::Check => '\u{e070}',
            Icon::Minimise => '\u{e11f}',
            Icon::Maximise => '\u{e16a}',
            Icon::Restore => '\u{e0a2}',
            Icon::Send => '\u{e04e}',
            Icon::Stop => '\u{e16a}',
            Icon::Text => '\u{e197}',
            Icon::Translate => '\u{e103}',
            Icon::Enter => '\u{e0a5}',
            Icon::Star => '\u{e179}',
            Icon::Screen => '\u{e152}',
            Icon::Pin => '\u{e258}',
            Icon::Unpin => '\u{e2b5}',
            Icon::Back => '\u{e04c}',
            Icon::Grip => '\u{e0ee}',
            Icon::Picture => '\u{e0f9}',
            Icon::More => '\u{e0ba}',
            Icon::Search => '\u{e154}',
            Icon::ChevronDown => '\u{e071}',
            Icon::ChevronUp => '\u{e074}',
            Icon::Forward => '\u{e04d}',
            Icon::Restart => '\u{e14b}',
            Icon::Shield => '\u{e15b}',
            Icon::External => '\u{e0bd}',
            Icon::Alert => '\u{e07b}',
            Icon::Glossary => '\u{e548}',
            Icon::Eye => '\u{e0be}',
            Icon::Flag => '\u{e0d6}',
            Icon::PanelLeft => '\u{e12d}',
            Icon::Square => '\u{e16a}',
            Icon::Circle => '\u{e07a}',
            Icon::Refresh => '\u{e148}',
            Icon::Zap => '\u{e1b3}',
            Icon::Target => '\u{e183}',
            Icon::Settings => '\u{e157}',
            Icon::Palette => '\u{e1dc}',
            Icon::CircleArrowOut => '\u{e3fe}',
            Icon::Chat => '\u{e119}',
            Icon::Scissors => '\u{e151}',
            Icon::Aperture => '\u{e044}',
            Icon::Maximize2 => '\u{e116}',
            Icon::AudioLines => '\u{e55e}',
            Icon::Sparkles => '\u{e416}',
            Icon::Music => '\u{e125}',
            Icon::Keyboard => '\u{e283}',
            Icon::Puzzle => '\u{e29b}',
            Icon::Info => '\u{e0fe}',
            Icon::Focus => '\u{e29d}',
            Icon::Flask => '\u{e0da}',
            Icon::Pause => '\u{e131}',
            Icon::Play => '\u{e13f}',
            Icon::Trash => '\u{e18d}',
            Icon::Mic => '\u{e11b}',
            Icon::MicOff => '\u{e11c}',
            Icon::Video => '\u{e1a4}',
            Icon::Waveform => '\u{e55e}',
            Icon::Volume2 => '\u{e1aa}',
            Icon::VolumeX => '\u{e1ab}',
            Icon::Plus => '\u{e140}',
            Icon::Camera => '\u{e068}',
            Icon::Globe => '\u{e0eb}',
            Icon::SkipBack => '\u{e162}',
            Icon::SkipForward => '\u{e163}',
            Icon::StepBack => '\u{e3ec}',
            Icon::StepForward => '\u{e3ed}',
            Icon::Rewind => '\u{e14a}',
            Icon::FastForward => '\u{e0c1}',
            Icon::RotateCw => '\u{e14c}',
            Icon::RotateCcw => '\u{e14b}',
            Icon::Volume => '\u{e1a8}',
            Icon::Volume1 => '\u{e1a9}',
            Icon::Captions => '\u{e3a7}',
            Icon::CaptionsOff => '\u{e5c5}',
            Icon::PictureInPicture => '\u{e3b2}',
            Icon::Fullscreen => '\u{e115}',
            Icon::ExitFullscreen => '\u{e11d}',
            Icon::Gauge => '\u{e1be}',
            Icon::Repeat => '\u{e149}',
            Icon::Repeat1 => '\u{e1fc}',
            Icon::Shuffle => '\u{e161}',
            Icon::ListMusic => '\u{e2df}',
            Icon::ListVideo => '\u{e2e1}',
            Icon::Bookmark => '\u{e064}',
            Icon::Heart => '\u{e0f5}',
            Icon::Users => '\u{e1a3}',
            Icon::ChevronLeft => '\u{e072}',
            Icon::ChevronRight => '\u{e073}',
            Icon::ZoomIn => '\u{e1b5}',
            Icon::ZoomOut => '\u{e1b6}',
            Icon::Scan => '\u{e256}',
            Icon::FlipHorizontal => '\u{e361}',
            Icon::FlipVertical => '\u{e363}',
            Icon::Columns2 => '\u{e09c}',
            Icon::Grid2x2 => '\u{e503}',
            Icon::Link => '\u{e107}',
            Icon::Presentation => '\u{e4b2}',
            Icon::Wallpaper => '\u{e44f}',
            Icon::Crop => '\u{e0af}',
            Icon::Pencil => '\u{e1f8}',
            Icon::Undo => '\u{e2a0}',
            Icon::Redo => '\u{e29f}',
            Icon::PanelRight => '\u{e435}',
            Icon::Copy => '\u{e0a2}',
            Icon::Share => '\u{e158}',
            Icon::Minus => '\u{e11f}',
            Icon::Images => '\u{e5c8}',
            Icon::Film => '\u{e0d4}',
            Icon::Folder => '\u{e0dc}',
            Icon::FolderOpen => '\u{e246}',
            Icon::FolderPlus => '\u{e0de}',
            Icon::Album => '\u{e03b}',
            Icon::Library => '\u{e105}',
            Icon::Calendar => '\u{e067}',
            Icon::Clock => '\u{e08b}',
            Icon::History => '\u{e1f4}',
            Icon::Disc => '\u{e498}',
            Icon::SlidersHorizontal => '\u{e299}',
            Icon::Filter => '\u{e0d5}',
            Icon::ListFilter => '\u{e464}',
            Icon::MapPin => '\u{e114}',
            Icon::Map => '\u{e113}',
            Icon::CircleCheck => '\u{e225}',
            Icon::Tag => '\u{e182}',
            Icon::LayoutGrid => '\u{e104}',
            Icon::Rows2 => '\u{e43d}',
            Icon::List => '\u{e10b}',
            Icon::ArrowUpDown => '\u{e380}',
            Icon::Layers => '\u{e52d}',
            Icon::Archive => '\u{e045}',
            Icon::ImagePlus => '\u{e1f6}',
            Icon::HardDrive => '\u{e0f0}',
            Icon::Unplug => '\u{e461}',
            Icon::Server => '\u{e156}',
            Icon::Cloud => '\u{e08c}',
            Icon::CloudOff => '\u{e091}',
            Icon::EyeOff => '\u{e0bf}',
            Icon::ChartPie => '\u{e06f}',
            Icon::Command => '\u{e09e}',
            Icon::Upload => '\u{e19d}',
            Icon::Lock => '\u{e10e}',
            Icon::House => '\u{e0f8}',
            Icon::Smartphone => '\u{e166}',
            Icon::Tv => '\u{e194}',
            Icon::Cast => '\u{e06a}',
            Icon::Clapperboard => '\u{e29a}',
            Icon::TriangleAlert => '\u{e192}',
            Icon::Hand => '\u{e1d6}',
            Icon::Sun => '\u{e17b}',
            Icon::Moon => '\u{e121}',
            Icon::Monitor => '\u{e120}',
            Icon::Cpu => '\u{e0ad}',
            Icon::ArrowUpRight => '\u{e051}',
            Icon::Ruler => '\u{e14e}',
            Icon::Eraser => '\u{e28e}',
            Icon::ListStart => '\u{e2e0}',
            Icon::ListPlus => '\u{e23e}',
            Icon::File => '\u{e0c4}',
            Icon::FolderMinus => '\u{e0dd}',
            Icon::TextSelect => '\u{e3e1}',
            Icon::ClipboardPaste => '\u{e3eb}',
            Icon::AppWindow => '\u{e42a}',
            Icon::Code => '\u{e097}',
            Icon::FileText => '\u{e0d0}',
            Icon::Pulse => '\u{e038}',
            Icon::BatteryLow => '\u{e05a}',
        }
    }
}

/// `icon` at `px`.
pub fn icon<'a>(icon: Icon, px: f32) -> Text<'a> {
    text(icon.glyph()).font(FONT).size(super::scale::len(px))
}

/// A raw glyph of the icon font at `px` (a tool's icon).
pub fn glyph<'a>(glyph: char, px: f32) -> Text<'a> {
    text(glyph).font(FONT).size(super::scale::len(px))
}

#[cfg(test)]
#[path = "icon_tests.rs"]
mod tests;
