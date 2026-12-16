//! Languages, and the texts the program writes itself.
//!
//! The table here is for the background program: the tray menu and on-screen
//! messages. The settings window has a table of its own.

use serde::{Deserialize, Serialize};

/// An interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-TW")]
    TraditionalChinese,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Language; 3] =
        [Language::English, Language::TraditionalChinese, Language::SimplifiedChinese];

    /// The language for a locale name such as `zh-Hant-HK`, `zh-CN` or `de-DE`.
    pub fn from_locale(locale: &str) -> Language {
        let locale = locale.to_ascii_lowercase().replace('_', "-");
        let mut parts = locale.split('-');
        if parts.next() != Some("zh") {
            return Language::English;
        }
        match parts.next() {
            Some("hant" | "tw" | "hk" | "mo") => Language::TraditionalChinese,
            _ => Language::SimplifiedChinese,
        }
    }

    /// Its tag, as in the config.
    pub fn tag(self) -> &'static str {
        self.pick(["en", "zh-TW", "zh-CN"])
    }

    /// Its name in itself.
    pub fn name(self) -> &'static str {
        self.pick(["English", "繁體中文", "简体中文"])
    }

    /// The one of English, Traditional and Simplified Chinese that is this.
    pub fn pick<T>(self, [en, zh_tw, zh_cn]: [T; 3]) -> T {
        match self {
            Language::English => en,
            Language::TraditionalChinese => zh_tw,
            Language::SimplifiedChinese => zh_cn,
        }
    }

    pub fn texts(self) -> &'static Texts {
        self.pick([&EN, &ZH_TW, &ZH_CN])
    }
}

/// Put `values` in place of the `{}`s of a text, in order.
pub fn fill(template: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut values = values.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        out.push_str(values.next().copied().unwrap_or_default());
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

macro_rules! texts {
    ($($name:ident: $en:literal, $tw:literal, $cn:literal;)*) => {
        /// Every text, in one language. `{}` stands for a value (see [`fill`]).
        #[derive(Debug)]
        pub struct Texts {
            $(#[doc = $en] pub $name: &'static str,)*
        }
        static EN: Texts = Texts { $($name: $en,)* };
        static ZH_TW: Texts = Texts { $($name: $tw,)* };
        static ZH_CN: Texts = Texts { $($name: $cn,)* };
        #[cfg(test)]
        const ALL: &[(&str, [&str; 3])] = &[$((stringify!($name), [$en, $tw, $cn]),)*];
    };
}

texts! {
    // The tray.
    tray_enabled: "Gestures on", "啟用手勢", "启用手势";
    tray_ignore: "Ignore the next press", "忽略下一次手勢", "忽略下一次手势";
    tray_settings: "Settings…", "設定…", "设置…";
    tray_reload: "Reload the settings file", "重新載入設定檔", "重新加载配置";
    tray_autostart: "Start with Windows", "開機時啟動", "开机启动";
    tray_quit: "Quit", "結束", "退出";
    tray_paused: "MouseFlick (paused)", "MouseFlick（已暫停）", "MouseFlick（已暂停）";

    // On-screen messages.
    paused: "Gestures paused", "手勢已暫停", "手势已暂停";
    paused_no_tray: "Gestures paused. Start MouseFlick again to resume.",
        "手勢已暫停，再次執行 MouseFlick 即可恢復", "手势已暂停，再次运行 MouseFlick 即可恢复";
    resumed: "Gestures resumed", "手勢已恢復", "手势已恢复";
    first_run: "MouseFlick is ready. It will start with Windows, with no more prompts.\nTo change that, untick “Start with Windows” in the tray menu.",
        "MouseFlick 已就緒：以後登入 Windows 時會自動啟動，不再跳出提示\n不想開機啟動的話，可以在系統匣選單取消「開機時啟動」",
        "MouseFlick 已配置好：以后登录 Windows 时自动启动，不再弹出提示\n不想开机启动，可以在托盘菜单里取消“开机启动”";
    no_task: "Could not set up the start-up task: Windows will ask for permission every time MouseFlick starts.",
        "無法建立啟動工作：以後每次啟動 MouseFlick 都要在提示中選「是」",
        "没能创建启动任务：以后每次启动 MouseFlick 都要在提示里选“是”";
    config_damaged: "The settings file is damaged; using the last good version: {}",
        "設定檔有誤，暫時使用上一份正常的設定：{}", "配置文件有误，暂用上一份正常的配置：{}";
    config_rejected: "The settings file has an error; keeping the current settings: {}",
        "設定檔有誤，仍使用目前的設定：{}", "配置文件有误，仍使用之前的配置：{}";
    action_failed: "“{}” did not run completely: {}", "「{}」沒有完全執行：{}", "“{}”没有完全执行：{}";
    strokeit_running: "StrokeIt is running too. Two gesture programs get in each other's way; please quit StrokeIt.",
        "StrokeIt 也在執行：兩個手勢程式會互相干擾，請結束 StrokeIt",
        "StrokeIt 也在运行：两个手势程序会互相干扰，请退出 StrokeIt";
    draw_to_learn: "Draw the gesture to learn", "請畫出要學習的手勢", "请画出要学习的手势";
    learn_question: "No action uses this gesture (it reads as {}).\n\nOpen the settings to teach it?",
        "這個手勢沒有對應的動作（讀作 {}）。\n\n要開啟設定，把它學習成一個手勢嗎？",
        "这个手势没有对应的动作（读作 {}）。\n\n要打开设置，把它学习为一个手势吗？";
    rights_declined: "MouseFlick needs administrator rights, and did not get them, so it has not started.\n\nWithout them, Windows hides the mouse from it over the windows of programs run as administrator, and drops the keys it sends them.\n\nPlease start MouseFlick again and answer “Yes”.",
        "MouseFlick 需要系統管理員權限，這次沒有取得，所以沒有啟動。\n\n沒有這個權限時，Windows 不讓它看到以系統管理員身分執行的視窗上的滑鼠，也會丟掉它送過去的按鍵。\n\n請重新執行 MouseFlick，並在提示中選「是」。",
        "MouseFlick 需要管理员权限，这次没有拿到，所以没有启动。\n\n没有这个权限时，Windows 不让它看到以管理员身份运行的窗口上的鼠标，也会丢掉它发过去的按键。\n\n请重新运行 MouseFlick，并在提示里选“是”。";
    rights_missing: "MouseFlick needs administrator rights, which this Windows account cannot get.",
        "MouseFlick 需要系統管理員權限，但目前的 Windows 帳戶無法取得。",
        "MouseFlick 需要管理员权限，但当前的 Windows 账户拿不到。";
    rights_failed: "MouseFlick needs administrator rights, and Windows could not ask for them: {}",
        "MouseFlick 需要系統管理員權限，但 Windows 無法顯示提示：{}",
        "MouseFlick 需要管理员权限，但 Windows 没能弹出提示：{}";
    keeps_crashing: "MouseFlick keeps failing and has stopped trying. Details are in mouseflick.log.",
        "MouseFlick 連續發生錯誤，已停止重試。詳情請見 mouseflick.log。",
        "MouseFlick 连续出错，已停止重试。详情见 mouseflick.log。";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales() {
        for (locale, language) in [
            ("en-US", Language::English),
            ("de-DE", Language::English),
            ("zh-TW", Language::TraditionalChinese),
            ("zh-Hant-HK", Language::TraditionalChinese),
            ("zh_CN", Language::SimplifiedChinese),
            ("zh-Hans-SG", Language::SimplifiedChinese),
        ] {
            assert_eq!(Language::from_locale(locale), language, "{locale}");
        }
        for language in Language::ALL {
            assert_eq!(Language::from_locale(language.tag()), language);
        }
    }

    #[test]
    fn translations_take_the_same_values() {
        for (name, texts) in ALL {
            let counts = texts.map(|t| t.matches("{}").count());
            assert!(counts[0] == counts[1] && counts[1] == counts[2], "{name}");
            assert!(texts.iter().all(|t| !t.trim().is_empty()), "{name}");
        }
    }

    #[test]
    fn filling_in() {
        assert_eq!(fill("“{}” failed: {}", &["Copy", "a {} b"]), "“Copy” failed: a {} b");
        assert_eq!(fill("{} and {}", &["one"]), "one and ");
    }
}
