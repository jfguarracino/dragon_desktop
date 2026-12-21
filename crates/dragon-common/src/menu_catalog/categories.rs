//! BesOS launcher categories, XDG category mapping, and `MenuAppEntry` search/sorting.

/// BesOS launcher navigation categories shared across Taskbar Rollout Menu
/// and Dock Overview side pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuCategory {
    AllApplications,
    Accessories,
    Internet,
    Office,
    Studio,
    Games,
    Science,
    Preferences,
    Administration,
    Favourites,
    RecentFiles,
}

impl MenuCategory {
    pub const ALL: &'static [MenuCategory] = &[
        MenuCategory::AllApplications,
        MenuCategory::Accessories,
        MenuCategory::Internet,
        MenuCategory::Office,
        MenuCategory::Studio,
        MenuCategory::Games,
        MenuCategory::Science,
        MenuCategory::Preferences,
        MenuCategory::Administration,
        MenuCategory::Favourites,
        MenuCategory::RecentFiles,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MenuCategory::AllApplications => "all",
            MenuCategory::Accessories => "accessories",
            MenuCategory::Internet => "internet",
            MenuCategory::Office => "office",
            MenuCategory::Studio => "studio",
            MenuCategory::Games => "games",
            MenuCategory::Science => "science",
            MenuCategory::Preferences => "preferences",
            MenuCategory::Administration => "administration",
            MenuCategory::Favourites => "favourites",
            MenuCategory::RecentFiles => "recent",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MenuCategory::AllApplications => "All Applications",
            MenuCategory::Accessories => "Accessories",
            MenuCategory::Internet => "Internet",
            MenuCategory::Office => "Office",
            MenuCategory::Studio => "Studio",
            MenuCategory::Games => "Games",
            MenuCategory::Science => "Science",
            MenuCategory::Preferences => "Preferences",
            MenuCategory::Administration => "Administration",
            MenuCategory::Favourites => "Favourites",
            MenuCategory::RecentFiles => "Recent Files",
        }
    }

    pub fn icon_stem(self) -> &'static str {
        match self {
            MenuCategory::AllApplications => "cat-all",
            MenuCategory::Accessories => "cat-accessories",
            MenuCategory::Internet => "cat-internet",
            MenuCategory::Office => "cat-office",
            MenuCategory::Studio => "cat-studio",
            MenuCategory::Games => "cat-games",
            MenuCategory::Science => "cat-science",
            MenuCategory::Preferences => "cat-preferences",
            MenuCategory::Administration => "cat-administration",
            MenuCategory::Favourites => "cat-favourites",
            MenuCategory::RecentFiles => "cat-recent",
        }
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }
}

/// Case-insensitive alphabetical ordering by display title (with deterministic
/// exact-title and `app_id` tie-breakers) used across all Start Menu & Launchpad views.
pub fn cmp_menu_entries_alpha(a: &MenuAppEntry, b: &MenuAppEntry) -> std::cmp::Ordering {
    a.title
        .to_lowercase()
        .cmp(&b.title.to_lowercase())
        .then_with(|| a.title.cmp(&b.title))
        .then_with(|| a.app_id.cmp(&b.app_id))
}

/// Unified entry displayed in the Rollout Menu results pane or Dock Overview grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuAppEntry {
    pub app_id: String,
    pub title: String,
    pub subtitle: String,
    pub command: String,
    pub args: Vec<String>,
    pub icon_stem: String,
    pub categories: Vec<MenuCategory>,
    pub is_favourite: bool,
    pub is_recent_file: bool,
    pub live_only: bool,
}

impl MenuAppEntry {
    pub fn matches_category(&self, cat: MenuCategory) -> bool {
        match cat {
            MenuCategory::AllApplications => !self.is_recent_file,
            MenuCategory::Favourites => self.is_favourite && !self.is_recent_file,
            MenuCategory::RecentFiles => self.is_recent_file,
            other => !self.is_recent_file && self.categories.contains(&other),
        }
    }

    pub fn search_score(&self, query_lower: &str) -> Option<u8> {
        if query_lower.is_empty() {
            return Some(0);
        }
        let title_l = self.title.to_ascii_lowercase();
        let sub_l = self.subtitle.to_ascii_lowercase();
        let cmd_l = self.command.to_ascii_lowercase();
        let id_l = self.app_id.to_ascii_lowercase();
        if title_l.starts_with(query_lower) {
            Some(3)
        } else if title_l.contains(query_lower) {
            Some(2)
        } else if sub_l.contains(query_lower)
            || cmd_l.contains(query_lower)
            || id_l.contains(query_lower)
        {
            Some(1)
        } else {
            None
        }
    }
}

/// Maps FreeDesktop/XDG `Categories=` tokens into BesOS launcher categories.
pub fn map_xdg_categories(raw: &str) -> Vec<MenuCategory> {
    let mut cats = Vec::new();
    for tok in raw.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let mapped = match tok {
            "Utility" | "Archiving" | "Compression" | "TextEditor" | "Calculator"
            | "FileTools" | "Core" => Some(MenuCategory::Accessories),
            "Network" | "WebBrowser" | "Email" | "FileTransfer" | "Chat"
            | "InstantMessaging" | "Telephony" => Some(MenuCategory::Internet),
            "Office" | "WordProcessor" | "Spreadsheet" | "Presentation"
            | "Publishing" | "Calendar" | "ContactManagement" => Some(MenuCategory::Office),
            "AudioVideo" | "Audio" | "Video" | "Player" | "Recorder" | "Mixer"
            | "Graphics" | "2DGraphics" | "3DGraphics" | "Photography" | "Music"
            | "RasterGraphics" | "VectorGraphics" => Some(MenuCategory::Studio),
            "Game" | "ActionGame" | "AdventureGame" | "ArcadeGame" | "BoardGame"
            | "CardGame" | "Emulator" | "KidsGame" | "LogicGame" | "RolePlaying"
            | "Simulation" | "SportsGame" | "StrategyGame" => Some(MenuCategory::Games),
            "Science" | "Education" | "Math" | "Astronomy" | "Biology" | "Chemistry"
            | "Physics" | "Engineering" | "Geology" | "DataVisualization"
            | "Electronics" => Some(MenuCategory::Science),
            "Settings" | "DesktopSettings" | "HardwareSettings" | "Accessibility"
            | "Screensaver" => Some(MenuCategory::Preferences),
            "System" | "Monitor" | "PackageManager" | "Security" | "TerminalEmulator"
            | "Filesystem" => Some(MenuCategory::Administration),
            _ => None,
        };
        if let Some(c) = mapped {
            if !cats.contains(&c) {
                cats.push(c);
            }
        }
    }
    if cats.is_empty() {
        cats.push(MenuCategory::Accessories);
    }
    cats
}
