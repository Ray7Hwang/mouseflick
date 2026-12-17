//! The command library: everyday things to do in Windows, ready to give a
//! gesture. Only commands: which gesture runs what is up to the actions.
//!
//! Every entry is made of commands MouseFlick already runs (keys, window
//! operations, programs). Picking one copies its commands and its name into
//! an action; the action keeps no tie to the entry.

use mouseflick_core::command::{Command, ControlOp, ShowState, WindowOp};
use mouseflick_core::i18n::Language;
use mouseflick_core::tile::Part;

use crate::words::Words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Edit,
    Window,
    Browser,
    System,
    Media,
    Open,
    Own,
}

impl Kind {
    pub fn title(self, w: &Words) -> &'static str {
        match self {
            Kind::Edit => w.k_edit,
            Kind::Window => w.k_window,
            Kind::Browser => w.k_browser,
            Kind::System => w.k_system,
            Kind::Media => w.k_media,
            Kind::Open => w.k_open,
            Kind::Own => w.k_own,
        }
    }
}

pub struct Entry {
    pub kind: Kind,
    names: [&'static str; 3],
    pub commands: Vec<Command>,
}

impl Entry {
    pub fn name(&self, language: Language) -> &'static str {
        language.pick(self.names)
    }
}

fn keys(kind: Kind, names: [&'static str; 3], keys: &str) -> Entry {
    Entry { kind, names, commands: vec![Command::Keys { keys: keys.into() }] }
}

fn window(names: [&'static str; 3], op: WindowOp) -> Entry {
    Entry { kind: Kind::Window, names, commands: vec![Command::Window { op }] }
}

fn run(names: [&'static str; 3], target: &str) -> Entry {
    let command = Command::Run {
        target: target.into(),
        args: String::new(),
        dir: String::new(),
        show: ShowState::Normal,
    };
    Entry { kind: Kind::Open, names, commands: vec![command] }
}

fn own(names: [&'static str; 3], op: ControlOp) -> Entry {
    Entry { kind: Kind::Own, names, commands: vec![Command::Control { op }] }
}

/// The whole library, in the order it is shown.
pub fn all() -> Vec<Entry> {
    use Kind::*;
    let tile = |part| WindowOp::Tile { part };
    vec![
        keys(Edit, ["Copy", "複製", "复制"], "Ctrl+C"),
        keys(Edit, ["Paste", "貼上", "粘贴"], "Ctrl+V"),
        keys(Edit, ["Cut", "剪下", "剪切"], "Ctrl+X"),
        keys(Edit, ["Undo", "復原", "撤销"], "Ctrl+Z"),
        keys(Edit, ["Redo", "取消復原", "重做"], "Ctrl+Y"),
        keys(Edit, ["Select all", "全選", "全选"], "Ctrl+A"),
        keys(Edit, ["Save", "儲存", "保存"], "Ctrl+S"),
        keys(Edit, ["Find", "尋找", "查找"], "Ctrl+F"),
        keys(Edit, ["Clipboard history", "剪貼簿歷程記錄", "剪贴板历史"], "Win+V"),
        keys(Edit, ["Emoji", "表情符號", "表情符号"], "Win+."),
        window(["Maximize or restore", "最大化/還原", "最大化/还原"], WindowOp::ToggleMaximize),
        window(["Minimize", "最小化", "最小化"], WindowOp::Minimize),
        keys(Window, ["Close the window", "關閉視窗", "关闭窗口"], "Alt+F4"),
        window(["Always on top, or not", "切換置頂", "切换置顶"], WindowOp::ToggleTopmost),
        window(["A third of the screen", "1/3 視窗", "1/3 窗口"], tile(Part::Third)),
        window(["Half of the screen", "1/2 視窗", "1/2 窗口"], tile(Part::Half)),
        window(["Two thirds of the screen", "2/3 視窗", "2/3 窗口"], tile(Part::TwoThirds)),
        window(["Three quarters of the screen", "3/4 視窗", "3/4 窗口"], tile(Part::ThreeQuarters)),
        window(
            ["To the next monitor", "移到下一個螢幕", "移到下一个显示器"],
            WindowOp::NextMonitor { mouse: false },
        ),
        keys(Window, ["Show the desktop", "顯示桌面", "显示桌面"], "Win+D"),
        keys(Window, ["Switch windows", "切換視窗", "切换窗口"], "Alt+Tab"),
        keys(Window, ["Task view", "工作檢視", "任务视图"], "Win+Tab"),
        keys(Browser, ["Back", "上一頁", "后退"], "Alt+Left"),
        keys(Browser, ["Forward", "下一頁", "前进"], "Alt+Right"),
        keys(Browser, ["Refresh", "重新整理", "刷新"], "F5"),
        keys(Browser, ["New tab", "新增分頁", "新建标签页"], "Ctrl+T"),
        keys(Browser, ["Close the tab", "關閉分頁", "关闭标签页"], "Ctrl+W"),
        keys(Browser, ["Reopen the closed tab", "重新開啟關閉的分頁", "恢复关闭的标签页"], "Ctrl+Shift+T"),
        keys(Browser, ["Next tab", "下一個分頁", "下一个标签页"], "Ctrl+Tab"),
        keys(Browser, ["Previous tab", "上一個分頁", "上一个标签页"], "Ctrl+Shift+Tab"),
        keys(Browser, ["Page up", "向上翻頁", "向上翻页"], "PageUp"),
        keys(Browser, ["Page down", "向下翻頁", "向下翻页"], "PageDown"),
        keys(Browser, ["To the top", "回到頂端", "回到顶部"], "Home"),
        keys(Browser, ["To the bottom", "跳到底端", "跳到底部"], "End"),
        keys(Browser, ["Zoom in", "放大", "放大"], "Ctrl+="),
        keys(Browser, ["Zoom out", "縮小", "缩小"], "Ctrl+-"),
        keys(System, ["Lock the computer", "鎖定電腦", "锁定电脑"], "Win+L"),
        keys(System, ["Screenshot", "螢幕擷取", "截图"], "Win+Shift+S"),
        keys(System, ["Task Manager", "工作管理員", "任务管理器"], "Ctrl+Shift+Esc"),
        keys(System, ["File Explorer", "檔案總管", "文件资源管理器"], "Win+E"),
        keys(System, ["Windows settings", "Windows 設定", "Windows 设置"], "Win+I"),
        keys(System, ["Run", "執行", "运行"], "Win+R"),
        keys(System, ["Search", "搜尋", "搜索"], "Win+S"),
        keys(System, ["Notifications", "通知中心", "通知中心"], "Win+N"),
        keys(System, ["New desktop", "新增桌面", "新建虚拟桌面"], "Ctrl+Win+D"),
        keys(System, ["Desktop on the left", "左邊的桌面", "左边的虚拟桌面"], "Ctrl+Win+Left"),
        keys(System, ["Desktop on the right", "右邊的桌面", "右边的虚拟桌面"], "Ctrl+Win+Right"),
        Entry {
            kind: System,
            names: ["Turn the screen off", "關閉螢幕", "关闭显示器"],
            commands: vec![Command::MonitorOff],
        },
        keys(Media, ["Play or pause", "播放/暫停", "播放/暂停"], "MediaPlayPause"),
        keys(Media, ["Next track", "下一首", "下一首"], "MediaNext"),
        keys(Media, ["Previous track", "上一首", "上一首"], "MediaPrev"),
        keys(Media, ["Mute", "靜音", "静音"], "VolumeMute"),
        keys(Media, ["Louder", "音量加大", "音量加"], "VolumeUp"),
        keys(Media, ["Quieter", "音量減小", "音量减"], "VolumeDown"),
        Entry {
            kind: Open,
            names: ["Web browser", "網頁瀏覽器", "默认浏览器"],
            commands: vec![Command::Browser],
        },
        Entry {
            kind: Open, names: ["E-mail", "電子郵件", "默认邮件"], commands: vec![Command::Mail]
        },
        run(["Notepad", "記事本", "记事本"], "notepad.exe"),
        run(["Calculator", "小算盤", "计算器"], "calc.exe"),
        run(["Terminal", "終端機", "终端"], "wt.exe"),
        own(["Pause gestures", "暫停手勢", "暂停手势"], ControlOp::Pause),
        own(["MouseFlick settings", "MouseFlick 設定", "MouseFlick 设置"], ControlOp::Settings),
        own(["Learn the next gesture", "學習下一個手勢", "学习下一个手势"], ControlOp::Learn),
        own(["Ignore the next gesture", "略過下一個手勢", "忽略下一个手势"], ControlOp::IgnoreNext),
    ]
}

/// The kinds, in the order they are shown.
pub const KINDS: [Kind; 7] =
    [Kind::Edit, Kind::Window, Kind::Browser, Kind::System, Kind::Media, Kind::Open, Kind::Own];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_named_in_every_language_and_runs() {
        let all = all();
        assert!(all.len() > 50);
        for e in &all {
            assert!(e.names.iter().all(|n| !n.is_empty()));
            assert!(!e.commands.is_empty());
            for c in &e.commands {
                if let Command::Keys { keys } = c {
                    assert!(mouseflick_core::keys::parse(keys).is_ok(), "{keys}");
                }
            }
        }
        let names: std::collections::HashSet<_> = all.iter().map(|e| e.names[2]).collect();
        assert_eq!(names.len(), all.len(), "names are unique");
    }
}
