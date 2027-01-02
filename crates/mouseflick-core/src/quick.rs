//! Where a left click is made when the button goes down, and not when it
//! comes up: everywhere the user has not ruled out.

use crate::config::Config;
use crate::engine::{Apps, WindowInfo};

/// What is ruled out to begin with: trading, where a press that slid off the
/// button in time has saved some money.
pub const EXCEPT: [&str; 10] =
    ["TradingView", "Binance", "币安", "Hyperliquid", "OKX", "欧易", "Bybit", "Bitget", "Longbridge", "长桥"];

#[derive(Debug)]
pub struct QuickClicks {
    /// In lower case.
    except: Vec<String>,
    apps: Apps,
}

impl QuickClicks {
    pub fn new(config: &Config) -> QuickClicks {
        let words = config.preferences.quick_clicks_except.iter();
        let except = words.map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
        QuickClicks { except, apps: Apps::new(config) }
    }

    /// Whether they are wanted in this window. Not where gestures are off,
    /// either: the user wants to be left alone there.
    pub fn wanted(&self, window: &WindowInfo) -> bool {
        let (title, exe) = (window.title.to_lowercase(), window.exe.to_lowercase());
        let name = exe.strip_suffix(".exe").unwrap_or(&exe);
        !self.except.iter().any(|w| title.contains(w.as_str()) || *w == exe || w == name)
            && !self.apps.excludes(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{App, Identifier};

    #[test]
    fn where_they_are_wanted() {
        let mut config = Config::default();
        config.preferences.quick_clicks_except.extend(["Blender".into(), "game.exe".into(), " ".into()]);
        let mut app = App::new("Remote", vec![Identifier::exe("mstsc.exe")]);
        app.exclude = true;
        config.apps = vec![app, App::new("Firefox", vec![Identifier::exe("firefox.exe")])];
        let clicks = QuickClicks::new(&config);
        let wanted = |exe: &str, title: &str| {
            clicks.wanted(&WindowInfo { exe: exe.into(), class: String::new(), title: title.into() })
        };
        assert!(wanted("firefox.exe", "News — Firefox") && wanted("explorer.exe", ""));
        assert!(!wanted("firefox.exe", "BTCUSDT 97,000 | tradingview"));
        assert!(!wanted("chrome.exe", "BTCUSDT 永续 | 币安"));
        assert!(!wanted("blender.exe", "") && !wanted("game.exe", "") && !wanted("mstsc.exe", "Server"));
        // The name of a program counts whole.
        assert!(wanted("mygame.exe", ""));
    }
}
