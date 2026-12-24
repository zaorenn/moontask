//! MoonTask's settings in FoolMoon's Settings (`foolmoon_core::prefs`). What is changed there is a wish carried out here, by the
//! same commands and checks as a change in this window: the files keep their one writer.
//!
//! Left to this window: what asks Windows for rights, what deletes records, and what needs a list of its own (rules, readings,
//! thresholds). A page's row in FoolMoon opens the page here for those.

use super::*;
use crate::app_command::{AppCommand, RequestMeta};
use crate::frontend::units::ByteUnit;
use crate::settings::{
    BACKGROUND_INTERVALS, DesktopMonitorPatch, MONITOR_OPACITIES, Settings, TaskbarMonitorPatch,
    TrayPatch,
};
use foolmoon_core::prefs::{self, Choice, Item, Kind, Range, Sheet};
use serde_json::Map;

const ID: &str = "moontask";
/// The first sheet waits until the start is over, a change until the hand has let go.
const START: Duration = Duration::from_secs(6);
const SETTLE: Duration = Duration::from_millis(700);
/// How often it is looked whether a wish has been carried out.
const ANSWER: Duration = Duration::from_millis(40);

/// Interface animations are `motion.*` here but named by their controls there.
const MOTION: [&str; 2] = ["windowMotion", "uiMotion"];

/// What the window holds, gathered for the rows.
struct Now {
    /// The settings as they are kept (camelCase), with `autostart` beside them.
    kept: Value,
    fresh: Value,
    values: HashMap<&'static str, Value>,
}

impl Now {
    /// A kept setting by its JSON pointer.
    fn at(&self, path: &str) -> (Value, Value) {
        let of = |v: &Value| v.pointer(path).cloned().unwrap_or(Value::Null);
        (of(&self.kept), of(&self.fresh))
    }
}

/// One row: where its value is, and what it is called.
struct Row<'a>(&'a Now, Vec<Item>);

impl Row<'_> {
    fn add(&mut self, key: &str, kind: Kind, title: &str, sub: Option<&str>) -> &mut Item {
        let (value, default) = if key.starts_with('/') {
            self.0.at(key)
        } else {
            let value = self.0.values.get(key).cloned().unwrap_or(Value::Null);
            (value, fresh(key))
        };
        self.1.push(Item {
            key: key.trim_start_matches('/').replace('/', "."),
            title: label(title),
            sub: sub.map(label).unwrap_or_default(),
            kind,
            value,
            default,
            ..Item::default()
        });
        self.1.last_mut().expect("a row was just added")
    }

    fn switch(&mut self, key: &str, title: &str, sub: Option<&str>) {
        self.add(key, Kind::Switch, title, sub);
    }

    fn choice(
        &mut self,
        key: &str,
        title: &str,
        sub: Option<&str>,
        choices: impl IntoIterator<Item = (Value, String)>,
    ) {
        self.add(key, Kind::Choice, title, sub).choices = choices
            .into_iter()
            .map(|(value, label)| Choice { value, label })
            .collect();
    }

    /// Choices named under one key of the words.
    fn named(&mut self, key: &str, title: &str, sub: Option<&str>, under: &str, names: &[&str]) {
        let choices = names
            .iter()
            .map(|name| (json!(name), label(&format!("{under}.{name}"))))
            .collect::<Vec<_>>();
        self.choice(key, title, sub, choices);
    }
}

/// How a setting that is no part of settings.json starts out.
fn fresh(key: &str) -> Value {
    match key {
        "followLook" | leaks::ALERTS | dialogs::CONFIRM_END | tables::HOLD_ORDER => json!(true),
        "navPosition" => json!("top"),
        "uiScale" => json!(appearance::SCALE.default),
        "fontSize" => json!(appearance::FONT_SIZE.default),
        "vitalsMode" | model::USER_GROUPING => json!("auto"),
        "startPage" => json!(Page::Processes),
        "trayPage" => json!("current"),
        "memory.releaseHidden" => json!(DEFAULT_RELEASE_HIDDEN_MINUTES),
        "netUnit" => json!("bytes"),
        "interval" => json!(1000),
        _ => Value::Null,
    }
}

fn seconds(ms: u64) -> String {
    tr!("shell.interval.option", seconds = crate::regional::seconds(ms))
}

/// A page there; `open` is what MoonTask is started with to show its own.
fn page(id: &str, title: &str, part: &str, open: &str, rows: Row) -> prefs::Page {
    prefs::Page {
        id: id.into(),
        title: label(title),
        part: part.into(),
        open: open.into(),
        items: rows.1,
    }
}

impl Desktop {
    /// Whether this copy speaks for MoonTask: not a test's, nor one that shows made-up readings.
    fn speaks(&self) -> bool {
        !self.options.test && self.options.fixture.is_none()
    }

    /// The first sheet, and the wishes made while MoonTask was closed.
    pub(super) fn start_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.speaks() {
            return;
        }
        let wait = if prefs::wishes(ID).is_empty() { START } else { SETTLE };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.sheet_up = true;
                this.take_wishes(window, cx);
            });
        })
        .detach();
    }

    /// Something a row shows may be another by now: the sheet goes up once it has rested.
    pub(super) fn sheet_changed(&mut self, cx: &mut Context<Self>) {
        if !self.sheet_up {
            return;
        }
        self.sheet_serial += 1;
        let mine = self.sheet_serial;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                if this.sheet_serial == mine {
                    this.show_sheet(Map::new(), cx);
                }
            });
        })
        .detach();
    }

    /// Carries out what FoolMoon asked for.
    pub(super) fn take_wishes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sheet_up {
            return;
        }
        let seen = prefs::wishes(ID);
        if !seen.is_empty() {
            let sheet = self.sheet();
            for (key, value) in &seen {
                match sheet.item(key) {
                    Some(item) if item.takes(value) => {
                        let value = if value.is_null() { item.default.clone() } else { value.clone() };
                        if value != item.value {
                            self.carry_out(key, value, window, cx);
                        }
                    }
                    _ => log::warn!("Settings from FoolMoon: {key} does not take that"),
                }
            }
        }
        // the commands answer in a moment; the sheet that strikes the wishes out is the first one that has them all
        self.sheet_serial += 1;
        let mine = self.sheet_serial;
        cx.spawn(async move |this, cx| {
            let began = std::time::Instant::now();
            while !seen.is_empty() && began.elapsed() < SETTLE {
                cx.background_executor().timer(ANSWER).await;
                let there = this.update(cx, |this, _| {
                    let sheet = this.sheet();
                    seen.iter().all(|(key, value)| {
                        sheet.item(key).is_none_or(|item| {
                            let wanted = if value.is_null() { &item.default } else { value };
                            prefs::same(&item.value, wanted) || !item.takes(value)
                        })
                    })
                });
                if !matches!(there, Ok(false)) {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if this.sheet_serial == mine {
                    this.show_sheet(seen, cx);
                } else {
                    // another change took its place, and its sheet does not know these
                    let _ = prefs::settle(ID, &seen);
                }
            });
        })
        .detach();
    }

    fn show_sheet(&mut self, seen: Map<String, Value>, cx: &mut Context<Self>) {
        let sheet = self.sheet();
        cx.background_executor()
            .spawn(async move {
                let up = prefs::show(&sheet).and_then(|()| prefs::settle(ID, &seen));
                if let Err(error) = up {
                    log::warn!("Settings for FoolMoon: {error}");
                }
            })
            .detach();
    }

    fn carry_out(&mut self, key: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let on = value.as_bool().unwrap_or(false);
        let ms = value.as_u64().unwrap_or(0);
        // one member of a patch, named as the settings name it
        fn patch<T: serde::de::DeserializeOwned + Default>(key: &str, value: &Value) -> T {
            serde_json::from_value(json!({ key: value })).unwrap_or_default()
        }
        let command = match key {
            "followLook" => {
                crate::foolmoon_bridge::set_follow_look(on, &self.host, cx);
                return self.sheet_changed(cx);
            }
            "interval" => return self.act(FrontendAction::Interval(ms), window, cx),
            "language" => AppCommand::SetLanguage {
                language: serde_json::from_value(value).unwrap_or_default(),
            },
            "theme" => AppCommand::SetTheme { theme: serde_json::from_value(value).unwrap_or_default() },
            "autostart" => AppCommand::SetAutostart { enabled: on },
            "closeToTray" => AppCommand::SetCloseToTray { enabled: on },
            "history" => AppCommand::SetHistoryEnabled { enabled: on },
            "hardwareAcceleration" => AppCommand::SetHardwareAcceleration { enabled: on },
            "updateNotify" => AppCommand::SetUpdateNotify { enabled: on },
            "whatsNew" => AppCommand::SetWhatsNew { enabled: on },
            "trayVisible" => AppCommand::SetTray(patch::<TrayPatch>("visible", &value)),
            "trayIcon" => AppCommand::SetTray(patch::<TrayPatch>("icon", &value)),
            "trayCard" => AppCommand::SetTray(patch::<TrayPatch>("card", &value)),
            "trayMenu" => AppCommand::SetTray(patch::<TrayPatch>("menu", &value)),
            "minimizedInterval" | "trayInterval" => {
                let held = &self.held.settings.settings;
                AppCommand::SetBackgroundIntervals {
                    minimized: if key == "minimizedInterval" { ms } else { held.minimized_interval },
                    tray: if key == "trayInterval" { ms } else { held.tray_interval },
                }
            }
            _ => {
                if let Some(name) = key.strip_prefix("desktopMonitor.") {
                    AppCommand::SetDesktopMonitor(patch::<DesktopMonitorPatch>(name, &value))
                } else if let Some(name) = key.strip_prefix("taskbarMonitor.") {
                    AppCommand::SetTaskbarMonitor(patch::<TaskbarMonitorPatch>(name, &value))
                } else {
                    let value = if MOTION.contains(&key) {
                        json!(if on { "on" } else { "off" })
                    } else {
                        value
                    };
                    return self.preference(key, value, window, cx);
                }
            }
        };
        self.request(command, Some(Answer::Settings), RequestMeta::default(), window, cx);
    }

    fn sheet_now(&self) -> Now {
        let mut kept = serde_json::to_value(&self.held.settings.settings).unwrap_or_default();
        let mut fresh = serde_json::to_value(Settings::default()).unwrap_or_default();
        kept["autostart"] = json!(self.held.settings.autostart);
        fresh["autostart"] = json!(false);
        let motion = |key: &str| self.prefs.get::<Option<bool>>(key, None);
        let system = crate::platform::system_motion();
        let values = HashMap::from([
            ("followLook", json!(crate::foolmoon_bridge::follow_look())),
            ("navPosition", json!(if self.nav.nav_top { "top" } else { "side" })),
            ("uiScale", json!(self.nav.ui_scale)),
            ("fontSize", json!(self.nav.font_size)),
            ("vitalsMode", json!(self.prefs.get::<String>("vitalsMode", "auto".into()))),
            (
                model::USER_GROUPING,
                json!(model::UserGrouping::parse(&self.prefs.get(model::USER_GROUPING, Value::Null)).key()),
            ),
            (tables::HOLD_ORDER, json!(self.hover_holds_order())),
            (dialogs::CONFIRM_END, json!(self.prefs.get(dialogs::CONFIRM_END, true))),
            (leaks::ALERTS, json!(self.prefs.get(leaks::ALERTS, true))),
            ("startPage", json!(start_page(&self.prefs.get("startPage", Value::Null)))),
            ("trayPage", json!(self.prefs.get::<String>("trayPage", "current".into()))),
            ("windowMotion", json!(crate::window_motion::enabled())),
            ("uiMotion", json!(motion("motion.ui").unwrap_or(system))),
            (
                "motion.chartMode",
                json!(
                    self.prefs
                        .get::<Option<String>>("motion.chartMode", None)
                        .unwrap_or_else(|| if system { "fluid".into() } else { "off".into() })
                ),
            ),
            ("interval", json!(self.interval)),
            ("memory.releaseHidden", json!(self.release_hidden_minutes())),
            (units::PREFERENCE, json!(ByteUnit::current().key())),
            ("netUnit", json!(self.prefs.get::<String>("netUnit", "bytes".into()))),
            ("updateCheck", json!(self.held.settings.update_check)),
        ]);
        Now { kept, fresh, values }
    }

    /// Every setting offered there, as it is now.
    fn sheet(&self) -> Sheet {
        let now = self.sheet_now();
        let rows = || Row(&now, Vec::new());

        let mut look = rows();
        let languages = std::iter::once(crate::settings::Language::System)
            .chain(argus_core::i18n::Locale::ALL.into_iter().map(crate::settings::Language::Locale))
            .map(|language| {
                let name = match language {
                    crate::settings::Language::System => label("common.languageSystem"),
                    crate::settings::Language::Locale(locale) => {
                        label(&format!("common.languageName.{}", locale.tag().replace('-', "")))
                    }
                };
                (json!(language), name)
            });
        look.choice("/language", "settings.language.title", None, languages);
        look.switch("followLook", "settings.theme.followFoolmoon", Some("settings.theme.followFoolmoonDesc"));
        // its own theme shows only when it goes its own way
        if !crate::foolmoon_bridge::follow_look() {
            look.named("/theme", "settings.theme.title", None, "settings.theme", &["system", "light", "dark"]);
        }
        look.named(
            "navPosition",
            "settings.navigation.title",
            Some("settings.navigation.desc"),
            "settings.navigation",
            &["side", "top"],
        );
        for (setting, title, sub, unit) in [
            (&appearance::SCALE, "settings.appearance.scaleTitle", "settings.appearance.scaleDesc", "%"),
            (&appearance::FONT_SIZE, "settings.appearance.fontTitle", "settings.appearance.fontDesc", "px"),
        ] {
            let (min, max) = (*setting.range.start(), *setting.range.end());
            let step = if unit == "%" { 5. } else { 1. };
            let item = look.add(setting.key, Kind::Slider, title, Some(sub));
            item.range = Some(Range { min: f64::from(min), max: f64::from(max), step });
            item.words = unit.into();
        }
        look.named(
            "vitalsMode",
            "settings.vitals.title",
            Some("settings.vitals.desc"),
            "settings.vitals",
            &["auto", "show", "hide"],
        );
        look.named(
            model::USER_GROUPING,
            "settings.userGroups.title",
            Some("settings.userGroups.desc"),
            "settings.userGroups",
            &["auto", "on", "off"],
        );
        look.switch(tables::HOLD_ORDER, "settings.holdOrder.title", Some("settings.holdOrder.desc"));
        look.switch(dialogs::CONFIRM_END, "settings.confirmEnd.title", Some("settings.confirmEnd.desc"));
        look.switch(leaks::ALERTS, "settings.leaks.title", Some("settings.leaks.desc"));

        let mut start = rows();
        start.switch("/autostart", "settings.startup.autostart.title", Some("settings.startup.autostart.desc"));
        start.choice(
            "startPage",
            "settings.startup.startPage.title",
            Some("settings.startup.startPage.desc"),
            start_pages().map(|(page, _)| (json!(page), label(&format!("shell.page.{page}")))),
        );
        start.named(
            "trayPage",
            "settings.startup.trayPage.title",
            Some("settings.startup.trayPage.desc"),
            "settings.startup.trayPage",
            &["current", "default"],
        );
        start.switch("/closeToTray", "settings.startup.closeToTray.title", None);
        start.switch("/trayVisible", "components.tray.show.title", Some("components.tray.show.desc"));
        start.named(
            "/trayIcon",
            "components.tray.icon.title",
            Some("components.tray.icon.desc"),
            "components.tray.icon",
            &["logo", "load", "share", "number", "runner"],
        );
        start.switch("/trayCard", "components.tray.card.title", Some("components.tray.card.desc"));
        start.named(
            "/trayMenu",
            "components.tray.menu.title",
            Some("components.tray.menu.desc"),
            "components.tray.menu",
            &["panel", "menu"],
        );

        let opacities = || MONITOR_OPACITIES.iter().map(|percent| (json!(percent), format!("{percent}%")));
        let mut monitors = rows();
        monitors.switch("/desktopMonitor/enabled", "components.desktop.title", Some("components.desktop.desc"));
        monitors.named(
            "/desktopMonitor/layout",
            "components.desktop.layout.title",
            Some("components.desktop.layout.desc"),
            "components.desktop.layout",
            &["panel", "strip"],
        );
        monitors.named(
            "/desktopMonitor/style",
            "components.desktop.style.title",
            None,
            "components.desktop.style",
            &["list", "curves", "gauges"],
        );
        monitors.switch("/desktopMonitor/topmost", "components.desktop.topmost.title", None);
        monitors.switch("/desktopMonitor/locked", "components.desktop.locked.title", None);
        monitors.switch(
            "/desktopMonitor/clickThrough",
            "components.desktop.clickThrough.title",
            Some("components.desktop.clickThrough.desc"),
        );
        monitors.choice("/desktopMonitor/opacity", "components.desktop.opacity.title", None, opacities());
        monitors.switch("/taskbarMonitor/enabled", "components.taskbar.title", Some("components.taskbar.desc"));
        monitors.named(
            "/taskbarMonitor/place",
            "components.taskbar.place.title",
            Some("components.taskbar.place.desc"),
            "components.taskbar.place",
            &["tray", "start"],
        );
        monitors.named(
            "/taskbarMonitor/style",
            "components.taskbar.style.title",
            Some("components.taskbar.style.desc"),
            "components.taskbar.style",
            &["labels", "curves", "capsules", "figures"],
        );
        monitors.named(
            "/taskbarMonitor/size",
            "components.taskbar.size.title",
            Some("components.taskbar.size.desc"),
            "components.taskbar.size",
            &["small", "medium", "large"],
        );
        monitors.choice(
            "/taskbarMonitor/opacity",
            "components.taskbar.opacity.title",
            Some("components.taskbar.opacity.desc"),
            opacities(),
        );

        let mut motion = rows();
        motion.switch("windowMotion", "settings.motion.window.title", Some("settings.motion.window.desc"));
        motion.switch("uiMotion", "settings.motion.ui.title", Some("settings.motion.ui.desc"));
        let charts = ["fluid", "balanced", "pixel", "off"].map(|mode| {
            // (the frame rate depends on the screen the window is on: it is left out here)
            let name = label(&format!("settings.motion.chart.{mode}"));
            let name = if name.contains("{fps}") {
                name.split(['(', '（']).next().unwrap_or_default().trim().to_owned()
            } else {
                name
            };
            (json!(mode), name)
        });
        motion.choice(
            "motion.chartMode",
            "settings.motion.chart.title",
            Some("settings.motion.chart.desc"),
            charts,
        );
        motion.switch(
            "/hardwareAcceleration",
            "settings.motion.acceleration.title",
            Some("settings.motion.acceleration.desc"),
        );
        if let Some(item) = motion.1.last_mut() {
            item.later = true;
        }

        let mut data = rows();
        data.choice(
            "interval",
            "shell.interval.label",
            Some("settings.data.intervalDesc"),
            [500_u64, 1000, 2000, 5000].map(|ms| (json!(ms), seconds(ms))),
        );
        for (key, away) in [("/minimizedInterval", "minimized"), ("/trayInterval", "tray")] {
            data.choice(
                key,
                &format!("settings.data.{away}.title"),
                None,
                BACKGROUND_INTERVALS.map(|ms| (json!(ms), seconds(ms))),
            );
        }
        data.choice(
            "memory.releaseHidden",
            "settings.data.releaseHidden.title",
            Some("settings.data.releaseHidden.desc"),
            RELEASE_HIDDEN_MINUTES.map(|minutes| {
                let name = match minutes {
                    0 => label("settings.data.releaseHidden.never"),
                    _ => tr!("settings.data.releaseHidden.option", minutes = minutes),
                };
                (json!(minutes), name)
            }),
        );
        data.choice(
            units::PREFERENCE,
            "settings.data.byteUnit.title",
            Some("settings.data.byteUnit.desc"),
            ByteUnit::ALL
                .into_iter()
                .map(|unit| (json!(unit.key()), label(&format!("settings.data.byteUnit.{}", unit.key())))),
        );
        data.choice(
            "netUnit",
            "settings.data.netUnit.title",
            Some("settings.data.netUnit.desc"),
            [(json!("bytes"), "MB/s".to_owned()), (json!("bits"), "Mbps".to_owned())],
        );
        data.switch("/history", "settings.data.history.title", None);

        let mut update = rows();
        update.switch("/updateCheck", "settings.update.auto.title", Some("settings.update.auto.desc"));
        update.switch("/updateNotify", "settings.update.notify.title", Some("settings.update.notify.desc"));
        update.switch("/whatsNew", "settings.update.whatsNew.title", Some("settings.update.whatsNew.desc"));
        update.named(
            "/updateChannel",
            "settings.update.channel.label",
            Some("settings.update.channel.desc"),
            "settings.update.channel",
            &["stable", "beta"],
        );

        let settings = "--page settings";
        Sheet {
            app: ID.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            lang: argus_core::i18n::locale().tag().into(),
            pages: vec![
                page("look", "settings.sections.language", "", settings, look),
                page("startup", "settings.sections.startup", "", settings, start),
                page("monitors", "shell.page.components", "", "--page components", monitors),
                page("motion", "settings.sections.motion", "", settings, motion),
                page("data", "settings.sections.data", "", settings, data),
                page("update", "settings.sections.update", "", settings, update),
            ],
        }
    }
}
