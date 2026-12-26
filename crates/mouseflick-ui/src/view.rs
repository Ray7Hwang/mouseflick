//! From the state in [`Ui`] to what is on screen, and from the window's
//! callbacks back to [`Ui`].

use std::collections::HashMap;

use mouseflick_core::command::{Command, WindowOp};
use mouseflick_core::config::{Action, Appearance, Button};
use mouseflick_core::geometry::Point;
use mouseflick_core::gesture::ButtonGesture;
use mouseflick_core::i18n::{Language, fill};
use mouseflick_core::teach;
use mouseflick_core::tile::Part;
use mouseflick_win::main_window::Running;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::{Act, Question, Redraw, Ui, Update, with};
use crate::form::{self, Input};
use crate::gestures::{self, Pictures};
use crate::lists::{Groups, List};
use crate::words::labels;
use crate::{
    ActionRow, App, Chip, CommandGroup, CommandItem, Control, DialogText, Fact, Form, FormGroup, FormRow,
    Glyph, LibraryDetail, MenuItem, Page, SettingsWindow, Side, Theme, Tile, TileGroup, TopRow, catalog,
    describe,
};

/// How many gestures the overview lists.
const TOP: usize = 6;

type Same<T> = List<T, T>;
/// A group of the command library: its title, its entries and their keys.
type Shelf = (String, Vec<(CommandItem, Vec<String>)>);
type FormModel = Groups<form::Head, form::Row, FormRow, FormGroup>;

/// The lists on screen.
pub struct Shown {
    pictures: Pictures,
    language: Option<Language>,
    /// Where each row of the overview's list leads.
    top_targets: Vec<Option<(Option<usize>, usize)>>,
    top: Same<TopRow>,
    /// A row without its keys, and the keys.
    actions: List<(ActionRow, Vec<String>), ActionRow>,
    gestures: Same<Chip>,
    facts: Same<Fact>,
    form: FormModel,
    entry: FormModel,
    settings: FormModel,
    tiles: Groups<String, Tile, Tile, TileGroup>,
    catalog: Groups<String, (CommandItem, Vec<String>), CommandItem, CommandGroup>,
    samples: Same<Glyph>,
    guesses: Same<Tile>,
    menu: Same<MenuItem>,
}

impl Shown {
    pub fn new(window: &SettingsWindow) -> Shown {
        let shown = Shown {
            pictures: Pictures::default(),
            language: None,
            top_targets: Vec::new(),
            top: List::default(),
            actions: List::default(),
            gestures: List::default(),
            facts: List::default(),
            form: Groups::default(),
            entry: Groups::default(),
            settings: Groups::default(),
            tiles: Groups::default(),
            catalog: Groups::default(),
            samples: List::default(),
            guesses: List::default(),
            menu: List::default(),
        };
        let app = window.global::<App>();
        app.set_top(shown.top.model());
        app.set_actions(shown.actions.model());
        app.set_gestures(shown.gestures.model());
        app.set_facts(shown.facts.model());
        app.set_form(shown.form.model());
        app.set_entry(shown.entry.model());
        app.set_settings(shown.settings.model());
        app.set_tiles(shown.tiles.model());
        app.set_catalog(shown.catalog.model());
        app.set_samples(shown.samples.model());
        app.set_guesses(shown.guesses.model());
        app.set_menu(shown.menu.model());
        app.set_version(env!("CARGO_PKG_VERSION").into());
        window.global::<Theme>().set_scale(text_scale(mouseflick_win::paint::text_size_percent()));
        shown
    }
}

/// What Windows' "Text size" makes of the text: larger than 150%, the pages
/// would not fit a laptop's screen.
pub fn text_scale(percent: u32) -> f32 {
    percent.min(150) as f32 / 100.0
}

fn strings(list: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(list.iter().map(SharedString::from)))
}

fn show_form(model: &mut FormModel, rows: Vec<(form::Head, Vec<form::Row>)>) {
    let make = |r: &form::Row| FormRow {
        control: r.control,
        title: r.title.as_str().into(),
        hint: r.hint.as_str().into(),
        value: if r.control == Control::Menu { capitalized(&r.value) } else { r.value.as_str().into() },
        on: r.on,
        options: ModelRc::new(VecModel::from_iter(r.options.iter().map(|&o| capitalized(o)))),
        pick: r.pick,
        unit: r.unit.into(),
        error: r.error.as_str().into(),
    };
    model.show(rows, make, |i, (title, movable, removable), rows| FormGroup {
        id: i as i32,
        title: title.as_str().into(),
        movable: *movable,
        removable: *removable,
        rows,
    });
}

/// Choices are also used within sentences; alone, they start like one.
fn capitalized(text: &str) -> SharedString {
    let mut rest = text.chars();
    rest.next().map(|c| c.to_uppercase().chain(rest).collect::<String>()).unwrap_or_default().into()
}

/// `14475` as `14,475`.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Ui {
    /// Bring the window up to date.
    pub fn show(&mut self) {
        self.keep_selection_valid();
        let app = self.window.global::<App>();
        if self.shown.language != Some(self.language) {
            self.shown.language = Some(self.language);
            app.set_t(labels(self.language));
            let font = self.language.pick(["Segoe UI", "Microsoft JhengHei UI", "Microsoft YaHei UI"]);
            self.window.set_font(font.into());
        }
        app.set_page(self.page);
        app.set_pad(self.pad);
        app.set_drawer(self.drawer && self.page == Page::Actions);
        app.set_pen_right(self.pen_right());
        app.set_try_hint(fill(self.w.try_hint, &[self.pen_name()]).into());
        let appearance = match self.config.preferences.appearance {
            Appearance::System => 0,
            Appearance::Light => 1,
            Appearance::Dark => 2,
        };
        if self.window.get_appearance() != appearance {
            self.window.set_appearance(appearance);
            self.dress();
        }
        let w = self.w;
        let (state, hint) = match self.running {
            Running::On => {
                let button = gestures::button_name(self.config.preferences.trigger_button, w);
                (w.running, fill(w.running_hint, &[button]))
            }
            Running::Paused => (w.paused, w.paused_hint.into()),
            Running::Hung => (w.hung, w.hung_hint.into()),
            Running::No => (w.stopped, w.stopped_hint.into()),
        };
        app.set_state(state.into());
        app.set_state_hint(hint.into());
        app.set_paused(self.running == Running::Paused);
        app.set_running(matches!(self.running, Running::On | Running::Paused));
        app.set_can_undo(self.history.can_undo());
        app.set_can_redo(self.history.can_redo());
        app.set_toast(self.toast.text.as_str().into());
        app.set_toast_undo(self.toast.undo && self.history.can_undo());
        app.set_toast_shown(self.toast.shown);
        app.set_menu_open(!self.menu.is_empty());
        app.set_dialog(self.dialog());
        match self.page {
            Page::Overview => self.show_overview(),
            Page::Actions => self.show_actions(),
            Page::Library => self.show_library(false),
            Page::Commands => self.show_commands(),
            Page::Preferences => {
                let rows = self.rows(Form::Preferences);
                show_form(&mut self.shown.settings, rows);
            }
            Page::About => self.show_about(),
        }
    }

    /// After an undo or a change from outside, what was picked may be gone.
    fn keep_selection_valid(&mut self) {
        if self.scope.is_some_and(|i| i >= self.config.apps.len()) {
            self.scope = None;
            self.current = Some(0);
            self.side = Side::Gesture;
        }
        let count = self.actions().len();
        self.current = self.current.map(|i| i.min(count.saturating_sub(1))).filter(|_| count > 0);
        if self.current.is_none() && self.side == Side::Commands {
            self.side = Side::Gesture;
        }
        let gestures = self.action().map_or(0, |a| a.gestures.len());
        self.gesture = self.gesture.min(gestures.saturating_sub(1));
    }

    fn dialog(&self) -> DialogText {
        let w = self.w;
        let (title, text, buttons, danger) = match &self.question {
            None => return DialogText::default(),
            Some(Question::Restore) => {
                (w.restore_title.to_string(), w.restore_text.to_string(), vec![w.restore, w.cancel], true)
            }
            Some(Question::Import { from, found, skipped }) => {
                let actions = found.actions.len() + found.apps.iter().map(|a| a.actions.len()).sum::<usize>();
                let counts = [actions, found.apps.len(), found.gestures.len()].map(|n| n.to_string());
                let mut text = fill(w.import_found, &[&counts[0], &counts[1], &counts[2]]);
                if *skipped > 0 {
                    text.push_str(&format!("\n{}", fill(w.import_skipped, &[&skipped.to_string()])));
                }
                text.push_str(&format!("\n\n{}", w.import_how));
                (fill(w.import_title, &[from]), text, vec![w.merge, w.replace, w.cancel], false)
            }
        };
        let buttons: Vec<String> = buttons.into_iter().map(str::to_string).collect();
        DialogText { title: title.into(), text: text.into(), buttons: strings(&buttons), danger }
    }

    fn show_overview(&mut self) {
        let w = self.w;
        let app = self.window.global::<App>();
        app.set_fired(grouped(self.usage.fired).into());
        app.set_speed(self.speed.into());
        app.set_try_note(self.pad_note.as_str().into());
        let note = match self.mice.current() {
            _ if self.is_remote => w.speed_remote.into(),
            Some(mouse) if self.config.preferences.remember_pointer_speed => match mouse.speed {
                Some(_) => fill(w.speed_remembered, &[&form::mouse_name(&self.config, &self.mice, mouse, w)]),
                None => w.speed_new.into(),
            },
            _ => w.speed_shared.into(),
        };
        app.set_speed_note(note.into());

        let mut rows = Vec::new();
        self.shown.top_targets.clear();
        let top = self.usage.top();
        let most = top.first().map_or(1, |(_, n)| *n).max(1);
        for (gesture, count) in top.into_iter().take(TOP) {
            let target = self.action_for(gesture);
            let name = match target {
                Some((None, i)) => self.config.actions[i].name.clone(),
                Some((Some(app), i)) => self.config.apps[app].actions[i].name.clone(),
                None => gestures::name(gesture, w),
            };
            rows.push(TopRow {
                index: if target.is_some() { self.shown.top_targets.len() as i32 } else { -1 },
                name: name.into(),
                glyph: self.shown.pictures.of(&self.config, gesture),
                count: grouped(count).into(),
                share: count as f32 / most as f32,
            });
            self.shown.top_targets.push(target);
        }
        self.shown.top.show(rows, Clone::clone);
    }

    /// The action a gesture runs: an everyday one, or else a program's.
    fn action_for(&self, gesture: &str) -> Option<(Option<usize>, usize)> {
        let key = gestures::same_as(&self.config, gesture);
        let find = |list: &[Action]| {
            list.iter().position(|a| a.gestures.iter().any(|g| gestures::same_as(&self.config, g) == key))
        };
        if let Some(i) = find(&self.config.actions) {
            return Some((None, i));
        }
        self.config.apps.iter().enumerate().find_map(|(app, a)| Some((Some(app), find(&a.actions)?)))
    }

    fn show_actions(&mut self) {
        let w = self.w;
        let t = labels(self.language);
        let app = self.window.global::<App>();
        let program = self.scope.map(|i| &self.config.apps[i]);
        let scope = program.map_or(w.everywhere.into(), |a| {
            if a.exclude { fill(w.scope_off, &[&a.name]) } else { a.name.clone() }
        });
        app.set_scope(scope.into());
        app.set_scope_is_program(program.is_some());
        app.set_actions_in_all(self.actions().len() as i32);
        app.set_side(self.side);
        app.set_renaming(self.renaming.map_or(-1, |i| i as i32));
        let in_list = self.recording.as_ref().filter(|_| self.side != Side::Commands);
        app.set_recording(in_list.map_or(-1, |r| r.action as i32));
        app.set_recorded(in_list.map_or("", |r| r.held.as_str()).into());

        let rivals = gestures::rivals(&self.config, self.actions());
        let list = match self.scope {
            None => &self.config.actions,
            Some(i) => &self.config.apps[i].actions,
        };
        let mut rows = Vec::new();
        for i in self.found() {
            let a = &list[i];
            let keys = match a.commands.as_slice() {
                [Command::Keys { keys }] if keys.trim().is_empty() => vec![w.no_keys.to_string()],
                [Command::Keys { keys }] => caps(&describe::tidy_keys(keys)),
                _ => Vec::new(),
            };
            let part = match a.commands.as_slice() {
                [Command::Window { op: WindowOp::Tile { part } }] => Part::ALL.iter().position(|p| p == part),
                _ => None,
            };
            let gesture = a.gestures.first().map_or("", String::as_str);
            let row = ActionRow {
                index: i as i32,
                name: a.name.as_str().into(),
                on: a.enabled,
                glyph: self.shown.pictures.of(&self.config, gesture),
                keys: ModelRc::default(),
                // Named by what it does: once is enough.
                does: match describe::brief(&a.commands, self.language) {
                    does if keys.is_empty() && does != a.name => does.into(),
                    _ => "".into(),
                },
                part: part.map_or(-1, |p| p as i32),
                problem: a.enabled && !self.problems(a, rivals[i].map(|r| (r < i, &list[r]))).is_empty(),
                gesture: if gesture.is_empty() {
                    t.no_gesture_yet.clone()
                } else {
                    gestures::name(gesture, w).into()
                },
                uses: match a.gestures.iter().map(|g| self.usage.of(g)).sum::<u64>() {
                    0 => "".into(),
                    n => grouped(n).into(),
                },
            };
            rows.push((row, keys));
        }
        let current = self.current.map_or(-1, |i| i as i32);
        let current_at = rows.iter().position(|(row, _)| row.index == current);
        self.shown.actions.show(rows, |(row, keys)| ActionRow { keys: strings(keys), ..row.clone() });
        app.set_current(current);
        app.set_current_at(current_at.map_or(-1, |i| i as i32));
        match self.side {
            Side::Gesture => {
                self.show_gesture(&rivals);
                if self.drawer {
                    self.show_library(true);
                }
            }
            Side::Library => self.show_catalog(),
            side => {
                let (form, title) = match side {
                    Side::Commands => (Form::Commands, self.action().map(|a| a.name.clone())),
                    _ => (Form::Program, self.scope.map(|i| self.config.apps[i].name.clone())),
                };
                app.set_form_title(title.unwrap_or_default().into());
                let rows = self.rows(form);
                show_form(&mut self.shown.form, rows);
            }
        }
    }

    /// Gestures drawn with the left button: the pads take the right one, as
    /// the background program takes the left one wherever it is held.
    fn pen_right(&self) -> bool {
        self.config.preferences.trigger_button == Button::Left
    }

    fn pen_name(&self) -> &'static str {
        if self.pen_right() { self.w.right_button } else { self.w.left_button }
    }

    /// What keeps an action from working. `rival`: an action with the same
    /// gesture, and whether it comes first.
    fn problems(&self, action: &Action, rival: Option<(bool, &Action)>) -> Vec<String> {
        let w = self.w;
        let mut out = Vec::new();
        if action.gestures.is_empty() {
            out.push(w.no_gesture_hint.to_string());
        }
        for g in action.gestures.iter().filter(|g| !gestures::is_known(&self.config, g)) {
            out.push(fill(w.unknown_gesture, &[&gestures::name(g, w)]));
        }
        if let Some((comes_first, other)) = rival {
            out.push(fill(if comes_first { w.taken_later } else { w.taken_first }, &[&other.name]));
        }
        out.extend(action.commands.iter().filter_map(|c| describe::problem(c, w)));
        out
    }

    fn show_gesture(&mut self, rivals: &[Option<usize>]) {
        let w = self.w;
        let gesture = self.shown_gesture().unwrap_or_default().to_string();
        let app = self.window.global::<App>();
        app.set_redrawing(self.redraw != Redraw::No);
        let hint = if self.redraw == Redraw::Add && !gesture.is_empty() { w.add_hint } else { w.redraw_hint };
        let hint = fill(hint, &[self.pen_name()]);
        let note = if self.pad_note.is_empty() { &hint } else { &self.pad_note };
        app.set_redraw_note(note.into());
        app.set_glyph(self.shown.pictures.of(&self.config, &gesture));
        app.set_replay(self.replay);
        let (Some(index), Some(action)) = (self.current, self.action()) else {
            self.shown.gestures.show(Vec::new(), Clone::clone);
            return self.shown.facts.show(Vec::new(), Clone::clone);
        };
        let name = if gesture.is_empty() { w.no_gesture.into() } else { gestures::name(&gesture, w) };
        app.set_gesture(name.into());
        let uses = self.usage.of(&gesture);
        app.set_uses(if uses == 0 { String::new() } else { fill(w.uses, &[&grouped(uses)]) }.into());
        let chips = action.gestures.iter().enumerate().map(|(i, g)| Chip {
            id: i as i32,
            text: gestures::name(g, w).into(),
            picked: i == self.gesture,
        });
        let chips = chips.collect();

        let mut facts = Vec::new();
        let mut fact =
            |name: &str, text: String, bad| facts.push(Fact { name: name.into(), text: text.into(), bad });
        if !gesture.is_empty() {
            fact(w.fact_how, gestures::how(&self.config, &gesture, w), false);
        }
        fact(w.fact_does, describe::list(&action.commands, self.language), false);
        if action.enabled {
            let list = self.actions();
            let rival = rivals.get(index).copied().flatten().map(|r| (r < index, &list[r]));
            for problem in self.problems(action, rival) {
                fact(w.fact_note, problem, true);
            }
            let hidden = self.scope.and_then(|_| match self.action_for(&gesture) {
                Some((None, i)) => Some(&self.config.actions[i]),
                _ => None,
            });
            if let Some(global) = hidden.filter(|a| a.enabled) {
                fact(w.fact_note, fill(w.hides_global, &[&global.name]), false);
            }
        } else {
            fact(w.fact_note, w.is_off.into(), false);
        }
        self.shown.gestures.show(chips, Clone::clone);
        self.shown.facts.show(facts, Clone::clone);
    }

    fn tile(&mut self, name: &str, note: &str, picked: bool) -> Tile {
        Tile {
            title: gestures::name(name, self.w).into(),
            name: name.into(),
            glyph: self.shown.pictures.of(&self.config, name),
            on: self.config.gesture(name).is_none_or(|g| g.enabled) && gestures::is_known(&self.config, name),
            picked,
            note: note.into(),
        }
    }

    /// The gestures. `choosing`: in the drawer of an action, where each
    /// tells which action of the list has it; in the library, nothing of
    /// the actions.
    fn show_library(&mut self, choosing: bool) {
        let w = self.w;
        let mut users: HashMap<String, String> = HashMap::new();
        if choosing {
            for a in self.actions() {
                for g in &a.gestures {
                    users.entry(gestures::same_as(&self.config, g)).or_insert_with(|| a.name.clone());
                }
            }
        }
        let current =
            self.action().and_then(|a| a.gestures.first()).map(|g| gestures::same_as(&self.config, g));
        let catalogue = gestures::catalogue(&self.config);
        let is_there = catalogue.iter().any(|(_, names)| names.contains(&self.tile));
        if !is_there && self.config.gesture(&self.tile).is_none() && self.stroke.is_none() {
            self.tile = "Up".into();
        }
        let picked = self.tile.clone();
        let query = self.tile_query.trim().to_string();
        let mut groups = Vec::new();
        for (kind, names) in catalogue {
            let mut tiles = Vec::new();
            for name in names.iter().filter(|n| query.is_empty() || gestures::fits(n, &query, w)) {
                let key = gestures::same_as(&self.config, name);
                let user = users.get(&key).cloned().unwrap_or_default();
                let lit = if choosing { current.as_ref() == Some(&key) } else { *name == picked };
                tiles.push(self.tile(name, &user, lit));
            }
            if !tiles.is_empty() {
                groups.push((kind.title(w).to_string(), tiles));
            }
        }
        self.shown
            .tiles
            .show(groups, Clone::clone, |_, title, tiles| TileGroup { title: title.as_str().into(), tiles });

        let samples: Vec<Glyph> = match self.config.gesture(&picked) {
            Some(entry) => entry.samples.iter().map(|s| sample(s)).collect(),
            None => Vec::new(),
        };
        let note = if ButtonGesture::parse(&picked).is_some() {
            w.l_by_button.into()
        } else if gestures::is_lines(&self.config, &picked) {
            w.l_by_lines.into()
        } else if gestures::is_known(&self.config, &picked) {
            fill(w.l_by_shape, &[&samples.len().to_string()])
        } else {
            w.l_untaught.into()
        };
        self.shown.samples.show(samples, Clone::clone);

        let reading = self.stroke.as_ref().and_then(|(_, reading)| reading.clone());
        let mut guesses = Vec::new();
        let result = match &reading {
            None => String::new(),
            Some(r) if gestures::same_as(&self.config, r) == gestures::same_as(&self.config, &picked) => {
                fill(w.l_reads_right, &[&gestures::name(r, w)])
            }
            Some(r) => {
                guesses.push(self.tile(r, "", false));
                fill(w.l_reads, &[&gestures::name(r, w)])
            }
        };
        self.shown.guesses.show(guesses, Clone::clone);
        let detail = LibraryDetail {
            title: gestures::name(&picked, w).into(),
            glyph: self.shown.pictures.of(&self.config, &picked),
            note: note.into(),
        };
        let app = self.window.global::<App>();
        app.set_detail(detail);
        app.set_learn_result(result.into());
        app.set_can_learn(self.can_learn());
        app.set_learn_note(if self.pad_note.is_empty() { w.l_draw } else { &self.pad_note }.into());
        let rows = self.rows(Form::Gesture);
        show_form(&mut self.shown.entry, rows);
    }

    /// The command library, on its page or in the drawer.
    fn catalog_groups(&self, picked: Option<usize>) -> Vec<Shelf> {
        let w = self.w;
        let query = self.command_query.trim().to_lowercase();
        // Media keys are named by what they do: their names say nothing more.
        let item = |id: usize, name: &str, commands: &[Command], media: bool| {
            let keys = match commands {
                [Command::Keys { keys }] if !media => caps(&describe::tidy_keys(keys)),
                _ => Vec::new(),
            };
            let does = if media { String::new() } else { describe::brief(commands, self.language) };
            let found = query.is_empty()
                || name.to_lowercase().contains(&query)
                || does.to_lowercase().contains(&query)
                || keys.iter().any(|k| k.to_lowercase().contains(&query));
            found.then(|| {
                let shown = CommandItem {
                    id: id as i32,
                    name: name.into(),
                    keys: ModelRc::default(),
                    // Window steps are named by what they do: once is enough.
                    does: if keys.is_empty() && does != name { does.into() } else { "".into() },
                    picked: picked == Some(id),
                };
                (shown, keys)
            })
        };
        let all = catalog::all();
        let mut groups = Vec::new();
        for kind in catalog::KINDS {
            let items: Vec<_> = all
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == kind)
                .filter_map(|(id, e)| {
                    item(id, e.name(self.language), &e.commands, kind == catalog::Kind::Media)
                })
                .collect();
            if !items.is_empty() {
                groups.push((kind.title(w).to_string(), items));
            }
        }
        let mine: Vec<_> = self
            .config
            .library
            .iter()
            .enumerate()
            .filter_map(|(i, a)| item(crate::app::MINE + i, &a.name, &a.commands, false))
            .collect();
        if !mine.is_empty() {
            groups.push((w.k_mine.to_string(), mine));
        }
        let used: Vec<_> = crate::app::used_commands(&self.config)
            .iter()
            .enumerate()
            .filter_map(|(i, (name, commands))| item(crate::app::USED + i, name, commands, false))
            .collect();
        if !used.is_empty() {
            groups.push((w.k_used.to_string(), used));
        }
        groups
    }

    fn show_catalog_model(&mut self, groups: Vec<Shelf>) {
        self.shown.catalog.show(
            groups,
            |(item, keys)| CommandItem { keys: strings(keys), ..item.clone() },
            |_, title, items| CommandGroup { title: title.as_str().into(), items },
        );
    }

    /// The drawer: what the action could do.
    fn show_catalog(&mut self) {
        let commands = self.action().map(|a| a.commands.clone()).unwrap_or_default();
        let picked = self.catalog_id(&commands);
        let groups = self.catalog_groups(picked);
        self.show_catalog_model(groups);
    }

    /// Which entry of the library these commands are.
    fn catalog_id(&self, commands: &[Command]) -> Option<usize> {
        let built_in = catalog::all().iter().position(|e| e.commands == commands);
        let mine =
            || self.config.library.iter().position(|a| a.commands == commands).map(|i| crate::app::MINE + i);
        let used = || {
            crate::app::used_commands(&self.config)
                .iter()
                .position(|(_, c)| c == commands)
                .map(|i| crate::app::USED + i)
        };
        built_in.or_else(mine).or_else(used)
    }

    fn show_commands(&mut self) {
        let w = self.w;
        let mut groups = self.catalog_groups(Some(self.command_pick));
        let visible =
            groups.iter().flat_map(|(_, items)| items).any(|(i, _)| i.id as usize == self.command_pick);
        if !visible && let Some((first, _)) = groups.first().and_then(|(_, items)| items.first()) {
            self.command_pick = first.id as usize;
            for (item, _) in groups.iter_mut().flat_map(|(_, items)| items.iter_mut()) {
                item.picked = item.id as usize == self.command_pick;
            }
        }
        let kind = groups
            .iter()
            .find(|(_, items)| items.iter().any(|(i, _)| i.id as usize == self.command_pick))
            .map(|(title, _)| title.clone())
            .unwrap_or_default();
        self.show_catalog_model(groups);
        let app = self.window.global::<App>();
        let entry = crate::app::catalog_entry(&self.config, self.language, self.command_pick);
        let (name, commands) = entry.unwrap_or_default();
        let keys = match commands.as_slice() {
            [Command::Keys { keys }] => caps(&describe::tidy_keys(keys)),
            _ => Vec::new(),
        };
        app.set_command_name(name.into());
        app.set_command_kind(kind.into());
        app.set_command_does(describe::list(&commands, self.language).into());
        app.set_command_keys(strings(&keys));
        // One's own: its steps can be changed there.
        let mine = self.edited_mine();
        app.set_command_mine(mine);
        app.set_command_renaming(mine && self.renaming.is_some());
        let rows = if mine { self.rows(Form::Commands) } else { Vec::new() };
        show_form(&mut self.shown.form, rows);
        let _ = w;
    }

    fn show_about(&self) {
        let w = self.w;
        let app = self.window.global::<App>();
        let note = match &self.update {
            Update::Unasked => w.update_hint.into(),
            Update::Asking => w.update_asking.into(),
            Update::Newest => w.update_none.into(),
            Update::Unpublished => w.update_unpublished.into(),
            Update::Found(version) => fill(w.update_new, &[version]),
            Update::Failed(why) => fill(w.update_failed, &[why]),
        };
        app.set_update_note(note.into());
        app.set_update_found(matches!(self.update, Update::Found(_)));
        app.set_checking(matches!(self.update, Update::Asking));
    }

    /// Open a menu at a place in the window: below a button `h` high, or at
    /// the pointer if `h` is 0.
    fn open_menu(&mut self, kind: &str, (x, y, h): (f32, f32, f32)) {
        let items = match kind {
            "scope" => self.scope_menu(),
            "action" => self.action_menu(),
            "options" => self.options_menu(),
            "commands" => self.command_menu(),
            "gestures" => self.gesture_menu(),
            _ => Vec::new(),
        };
        self.menu = items.iter().map(|e| e.act.clone()).collect();
        let items = items.into_iter().enumerate().map(|(i, e)| MenuItem { id: i as i32, ..e.item }).collect();
        self.shown.menu.show(items, Clone::clone);
        let app = self.window.global::<App>();
        let gap = if h > 0.0 { 4.0 } else { 0.0 };
        app.set_menu_x(x);
        app.set_menu_y(y + h + gap);
        app.set_menu_top(y - gap);
    }

    fn scope_menu(&self) -> Vec<Entry> {
        let w = self.w;
        let mut out =
            vec![Entry::new(w.everywhere, Act::Scope(None)).ticked(self.scope.is_none()), Entry::line()];
        for (i, app) in self.config.apps.iter().enumerate() {
            let name = if app.exclude { fill(w.scope_off, &[&app.name]) } else { app.name.clone() };
            out.push(Entry::new(&name, Act::Scope(Some(i))).ticked(self.scope == Some(i)));
        }
        if !self.config.apps.is_empty() {
            out.push(Entry::line());
        }
        out.push(Entry::new(w.add_program, Act::AddProgram));
        out
    }

    fn action_menu(&self) -> Vec<Entry> {
        let w = self.w;
        let Some(action) = self.action() else { return Vec::new() };
        let (index, count) = (self.current.unwrap_or(0), self.actions().len());
        let t = labels(self.language);
        let mut out = vec![
            Entry::new(&t.rename, Act::Rename).keys("F2"),
            Entry::new(w.menu_record, Act::Record),
            Entry::new(w.menu_redraw, Act::Redraw),
            Entry::new(w.menu_add, Act::AddGesture),
        ];
        if action.gestures.len() > 1 {
            out.push(Entry::new(w.menu_unbind, Act::Unbind));
        }
        out.extend([
            Entry::new(w.menu_commands, Act::Commands),
            Entry::line(),
            Entry::new(w.cut, Act::Cut).keys("Ctrl+X"),
            Entry::new(w.copy, Act::Copy).keys("Ctrl+C"),
            Entry::new(w.paste, Act::Paste).keys("Ctrl+V").off(!self.has_clipboard()),
            Entry::line(),
            Entry::new(&t.move_up, Act::Move(-1)).keys("Alt+↑").off(index == 0),
            Entry::new(&t.move_down, Act::Move(1)).keys("Alt+↓").off(index + 1 >= count),
            Entry::new(if action.enabled { w.turn_off } else { w.turn_on }, Act::Toggle),
            Entry::new(w.delete, Act::Delete).keys("Del"),
        ]);
        out
    }

    fn options_menu(&mut self) -> Vec<Entry> {
        let Some((form, group, row)) = self.asked else { return Vec::new() };
        let Some(row) =
            self.rows(form).into_iter().nth(group).and_then(|(_, rows)| rows.into_iter().nth(row))
        else {
            return Vec::new();
        };
        let entry = |(i, option): (usize, &&str)| {
            Entry::new(&capitalized(option), Act::Option(i)).ticked(i as i32 == row.pick)
        };
        row.options.iter().enumerate().map(entry).collect()
    }

    fn command_menu(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        for (title, kinds) in describe::kinds(self.w) {
            out.push(Entry::heading(title));
            out.extend(kinds.into_iter().map(|(name, command)| Entry::new(name, Act::AddCommand(command))));
        }
        out
    }

    fn gesture_menu(&mut self) -> Vec<Entry> {
        let w = self.w;
        let mut out = Vec::new();
        for (kind, names) in gestures::catalogue(&self.config) {
            out.push(Entry::heading(kind.title(w)));
            for name in names {
                let mut entry = Entry::new(&gestures::name(&name, w), Act::Bind(name.clone()));
                entry.item.glyph = self.shown.pictures.of(&self.config, &name);
                out.push(entry);
            }
        }
        out
    }
}

/// A chord as the caps of its keys; several chords stay in one.
fn caps(keys: &str) -> Vec<String> {
    if keys.contains([' ', '[']) {
        return vec![keys.to_string()];
    }
    // The last key may be `+` itself.
    let (last, mods) = match keys.strip_suffix("++") {
        Some(rest) => ("+", rest),
        None => keys.rsplit_once('+').map_or((keys, ""), |(mods, last)| (last, mods)),
    };
    let last = match last {
        "" => "+",
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        other => other,
    };
    mods.split('+').filter(|m| !m.is_empty()).chain([last]).map(str::to_string).collect()
}

fn sample(points: &[[i32; 2]]) -> Glyph {
    let points: Vec<Point> = points.iter().map(|&p| p.into()).collect();
    gestures::line(&teach::fit_unit(&points))
}

struct Entry {
    item: MenuItem,
    act: Act,
}

impl Entry {
    fn new(text: &str, act: Act) -> Entry {
        Entry { item: MenuItem { text: text.into(), ..MenuItem::default() }, act }
    }

    fn heading(text: &str) -> Entry {
        Entry { item: MenuItem { text: text.into(), idle: true, ..MenuItem::default() }, act: Act::None }
    }

    fn line() -> Entry {
        Entry::heading("")
    }

    fn keys(mut self, keys: &str) -> Entry {
        self.item.keys = keys.into();
        self
    }

    fn ticked(mut self, ticked: bool) -> Entry {
        self.item.ticked = ticked;
        self
    }

    fn off(mut self, off: bool) -> Entry {
        self.item.off = off;
        self
    }
}

/// Indices come from the window as `i32`s.
fn at(index: i32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// Have the window's callbacks answered.
pub fn connect(window: &SettingsWindow) {
    let app = window.global::<App>();
    window.on_dark_changed(|_| {
        with(|ui| {
            ui.dress();
        });
    });

    app.on_go(|page| with(|ui| ui.go(page)));
    app.on_toggle_pause(|| with(Ui::toggle_pause));
    app.on_set_speed(|speed| with(|ui| ui.set_speed(speed)));
    app.on_open_action(|i| {
        with(|ui| {
            if let Some(&Some((scope, index))) = ui.shown.top_targets.get(at(i)) {
                ui.open_action(scope, index);
            }
        });
    });

    app.on_search_actions(|text| with(|ui| ui.query = text.into()));
    app.on_pick(|i| with(|ui| ui.pick(at(i))));
    app.on_toggle_action(|i| with(|ui| ui.toggle_action(at(i))));
    app.on_rename(|i| with(|ui| ui.renaming = Some(at(i))));
    app.on_renamed(|i, name| with(|ui| ui.renamed(at(i), &name)));
    app.on_rename_cancelled(|| with(|ui| ui.renamed(0, "")));
    app.on_record(|i| with(|ui| ui.record(at(i))));
    app.on_set_part(|i, part| with(|ui| ui.set_part(at(i), at(part))));
    app.on_new_action(|| with(Ui::new_action));
    app.on_open_program(|| with(Ui::toggle_program));
    app.on_shortcut(|key, control, shift, alt| {
        let mut taken = false;
        with(|ui| taken = ui.shortcut(&key, control, shift, alt));
        taken
    });

    app.on_pick_gesture(|i| {
        with(|ui| {
            ui.gesture = at(i);
            ui.replay += 1;
        });
    });
    app.on_redraw(|| with(Ui::toggle_redraw));
    app.on_stop_editing(|| with(Ui::stop_editing));
    app.on_open_drawer(|i, which| with(|ui| ui.open_drawer(at(i), which)));
    app.on_close_drawer(|| with(Ui::close_drawer));
    app.on_choose_gesture(|name| with(|ui| ui.choose_gesture(&name)));
    app.on_choose_command(|id| with(|ui| ui.choose_command(at(id))));
    app.on_custom_commands(|| with(Ui::custom_commands));
    app.on_search_commands(|text| with(|ui| ui.command_query = text.into()));
    app.on_pick_command(|id| {
        with(|ui| {
            ui.stop_recording();
            ui.renaming = None;
            ui.command_pick = at(id);
        });
    });
    app.on_new_command(|copy| with(|ui| ui.new_command(copy)));
    app.on_rename_command(|name| with(|ui| ui.rename_command(&name)));
    app.on_delete_command(|| with(Ui::delete_command));

    app.on_edit(|form, group, row, text| with(|ui| ui.apply(form, at(group), at(row), Input::Text(&text))));
    app.on_leave(|form, group, _| with(|ui| ui.left(form, at(group))));
    app.on_switched(|form, group, row, on| with(|ui| ui.apply(form, at(group), at(row), Input::Switch(on))));
    app.on_chosen(|form, group, row, i| {
        with(|ui| {
            // -1: a menu is about to be opened for it.
            ui.asked = Some((form, at(group), at(row)));
            if i >= 0 {
                ui.apply(form, at(group), at(row), Input::Pick(at(i)));
            }
        });
    });
    app.on_pressed(|form, group, row| {
        with(|ui| ui.apply(form, at(group), at(row), Input::Press));
    });
    app.on_move_group(|form, group, by| with(|ui| ui.move_group(form, at(group), by as isize)));

    app.on_search_gestures(|text| with(|ui| ui.tile_query = text.into()));
    app.on_pick_tile(|name| with(|ui| ui.pick_tile(&name)));
    app.on_new_gesture(|| with(Ui::new_gesture));
    app.on_remove_sample(|i| with(|ui| ui.remove_sample(at(i))));
    app.on_learn(|| with(Ui::learn));

    app.on_pen_down(|pad, x, y| with(|ui| ui.pen_down(pad, x, y)));
    app.on_pen_move(Ui::pen_move);
    app.on_pen_up(|| with(Ui::pen_up));

    app.on_check_updates(|| with(Ui::check_updates));
    app.on_open_link(|| with(|ui| ui.open_release_page()));

    app.on_open_menu(|kind, _, x, y, h| with(|ui| ui.open_menu(&kind, (x, y, h))));
    app.on_menu_chosen(|i| with(|ui| ui.menu_chosen(at(i))));
    app.on_close_menu(|| with(Ui::close_menu));
    app.on_dialog_answer(|i| with(|ui| ui.answer(at(i))));
    app.on_undo(|| with(Ui::undo));
    app.on_redo(|| with(Ui::redo));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_groups() {
        assert_eq!([0, 999, 1000, 14475, 1234567].map(grouped), ["0", "999", "1,000", "14,475", "1,234,567"]);
    }

    #[test]
    fn keycaps() {
        assert_eq!(caps("Ctrl+Shift+T"), ["Ctrl", "Shift", "T"]);
        assert_eq!(caps("Alt+Left"), ["Alt", "←"]);
        assert_eq!(caps("F5"), ["F5"]);
        assert_eq!(caps("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(caps("+"), ["+"]);
        assert_eq!(caps("Ctrl+K Ctrl+C"), ["Ctrl+K Ctrl+C"]);
    }
}
