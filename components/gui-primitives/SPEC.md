# lico-gui-primitives 0.0.63: the specification

**Purpose.** Provide the Layer-0 rendering primitives for the Lico window: software pixel blitting and clipping, dark/light/system theme colour mapping, scroll-step shift planning, cached `cosmic-text` labels/buttons/hitboxes, and drawn pixel icons, with no dependency on the window state (`App`, `UiState`), host, or OS windowing crates.

## Modules and Public API

| Item / Module | Key Exports |
|---|---|
| root (`lico_gui_primitives`) | `FONT_PX` (`14.0`), `BACKGROUND` (`0xFF10_1418`), `wide(c: char) -> bool` |
| `pixels` | `keep_rows`, `line_extent`, `Mode`, `Lines`, `rect`, `blit`, `blit_with`, `blend` |
| `theme` | `Choice` (`Dark`, `Light`, `System`), `Mode` (`Dark`, `Light`), `resolve`, `tone_with`, `set_mode`, `mode`, `Scope`, `scoped`, `tone`, `tone_ink`, `ALIKE`, `parse_system` |
| `lang` | `Lang` (`English`, `Korean`; `ALL`, `word`, `of_word`, `name`, `short` (`EN`, `한`), `next`), `Scope`, `scoped(lang)`, `as_is()` (what a person, an agent or a disk wrote), `say(text)`: the text of the language, or the text itself when the table does not have it |
| `look` | `Table`, `Scope`, `scoped`, `chosen`, `parse` |
| `words` | `known(code) -> Option<&str>`, `clause(code)`, `sentence(code)`, `tail(line)` |
| `scroll` | `Cause` (18 variants, `Cause::ALL`, `Cause::name`), `Extent`, `Key`, `LineRec`, `Overlay`, `Composed`, `Now`, `Shift`, `decide` |
| `controls` | `Rect`, `Action` (incl. `FileTab`, `CloseFileTab`), `FileSpot` (`Edit`, `Save`, `Fmt(MdFmt)`), `MdFmt` (15 variants, `MdFmt::ALL`, `MdFmt::id`, `MdFmt::label`), `SwitchPlace`, `switch_place`, `draw_pill`, `draw_switch`, `Dress`, `Hit`, `Controls` (`begin`, `label_buffer`, `glyph_spans`, `dressed_glyph_spans`, `width`, `text`, `dressed_width`, `dressed`, `draw_dressed`, `button`, `row`, `target`, `hit_at`, `hit_box_at`, `note(rect, text)`, `note_at(x, y)`: what a picture that is no button is, unless a box drawn later lies over it), `fill`, `wrap_cols` |
| `icons` | `Icon` (45 variants, `Icon::ALL`, `Icon::name`, `Icon::of_agent`), `draw` |

## Invariants

- **Layer-0 purity.** Zero dependencies on `lico-gui`, `lico-host`, `winit`, `softbuffer`, or any other `lico-*` component; only `cosmic-text` (`=0.19.0`) and `std`.
- **Theme thread isolation and involution.** `theme::mode()` is stored in a `thread_local!`; `theme::scoped` restores the prior mode on drop. `theme::tone_with(Mode::Light, color)` preserves alpha and mirrors lightness while preserving hue and chroma, so applying it twice returns the original colour. `tone` and `tone_ink` leave the four colours of `ALIKE` as they are in both looks.
- **Default-deny scroll step.** `scroll::decide` returns `Ok(Shift)` only when every pixel-affecting condition (`allowed`, buffer `age == 1`, scale, fonts, geometry, overlays, line alignment, `row_height`, and glyph overhangs) is verified harmless; otherwise it returns `Err(Cause)`.
- **Clipped pixel drawing.** `pixels::rect`, `pixels::blit_with`, and `icons::draw` clip every write strictly within the frame and target bounds.

## Dependencies

`cosmic-text = "=0.19.0"` and `std`.

## Tests

- 31 unit tests moved from `src/host/gui/src/gui/`:
  - `theme_tests.rs` (12): choice cycling, word parsing, system theme parsing/resolution, lightness mirroring involution, alpha preservation, thread-local isolation, `Scope` restoration, and `tone_ink`.
  - `scroll.rs` (5): upward shift geometry, bottom-only additions, all 17 non-shift `Cause` branches, dropped-line overhang bounds, and prompt/header overhang clamping.
  - `icons_tests.rs` (17): bounds clipping, visual/name uniqueness across all 42 icons, bar counts/holes on `Level`, speech bubble interior detail comparison, fold/unfold bars, centering, piece counts, `of_agent`, and too-small rectangles.
- Contract tests (`tests/contract.rs`): root constants and `wide()`, `pixels::blend`/`rect`/`keep_rows`/`blit_with`/`line_extent`, `controls::Controls` caching/hit-testing/`wrap_cols`, `theme`, `scroll`, and `icons`.
- 0.0.6 (M31-P07r): `Action::StopTurn`.

## Changes

0.0.63: Added `Controls::dressed_glyph_spans` (exact cached glyph spans and line width for dressed text) and `Action::{FileTab, CloseFileTab}` for persistent file editor tabs (`M33-P108`).

0.0.62: Updated AGY helper UI Korean translations in `lang/ko.txt` to `swarm` terminology (`Show swarm`, `Hide swarm`, `Swarm of this conversation`, `{#} swarm ...` with optional `[{}]` model suffix templates) (`M33-P107`).

0.0.61: Added Korean translation for `"Cached"` (`캐시`) used in the instant cached quota popover header freshness label (`M33-P106`).

0.0.60: Added Korean translation for `"3P (Claude / GPT)"` (`서드파티 (Claude / GPT)`) used in the AGY quota popover (`M33-P105`).

0.0.59: Added `MdFmt` (15 toolbar variants with `ALL`, `id`, `label`), `FileSpot::Fmt(MdFmt)`, and shared pill slide switch geometry/rendering (`SwitchPlace`, `switch_place`, `draw_pill`, `draw_switch`) (`M33-P103`).

0.0.58: Added `FileSpot::{Edit, Save}`, separated `labels` (`600`) and `dressed` (`4096`) cache eviction in `Controls::begin`, switched `dressed` storage to `HashMap<Dress, HashMap<String, (Buffer, f32)>>` for zero-allocation hit lookups, and added single-pass `Controls::draw_dressed` returning advance width (`M33-P101`).

0.0.57: Added `Action::{LimitsRefresh, LimitsReset}` and Korean translations for live quota refresh, reset credit counts, two-click direct in-Lico reset confirmation, and reset outcomes (`M33-P97`).

0.0.56: Added `Action::{LimitsClick, LimitsPopover, LimitsOpenUrl, PathReveal}` and `FileSpot::OpenExternal` plus Korean translations for the bottom-bar quota/reset popover (with official usage/reset page link) and OS file manager reveal actions (`M33-P94`, `M33-P95`).

0.0.55: Added `Icon::Dcue` (3-tier stacked workspace/data catalog layers icon) for the centered `[Dashboard, ncue, dcue]` toolbar trio and Korean translations for `dcue` and companion toggle notices (`M33-P93`).

0.0.54: Added `Icon::Ncue` (framed node/activity monitor pulse icon) and `Icon::Relay` (tab frame with bidirectional horizontal arrows) for the restructured Lico toolbar, keeping `Icon::Phone` for Voice STT dictation. Added Korean entries for `Relay`, `ncue`, and `Voice input`.

0.0.53: `Action::{DashboardTab, CloseDashboardTab, SearchTab, CloseSearchTab}` for dedicated Dashboard and Search tabs at the end of the chat tab bar (M33-P78).

0.0.52: Korean translations for Fleet Control approval outcomes, menu actions, and status flashes (M33-P75).

0.0.51: Korean translations for one-shot active-session broadcast approval outcomes (`Allowed: broadcast delivered.`, `Declined: nothing was broadcast.`, `Not done: broadcast could not be sent.`, M33-P74).

0.0.50: Korean translations for chat directory/file path action menus (`Open in file manager`, `Open externally`, M33-P73).

0.0.49: Korean translations for missing-folder `session.renew` recovery flashes guiding the user into `Move to folder...`.

0.0.48: Updated Korean tooltip translations for the resettable toolbar Automatic decision run counter (`Action::AutoLeft`).

0.0.47: Korean translations for the opt-in `agy may use my Chrome` setting and its toggle flash notices (M33-P68).

0.0.46: Retired Bot UI primitives (`Action::BotSwitch`, `Action::SidebarBotEntry`, the four retired Bot error codes `unknown_bot`/`bot_exists`/`bot_pinned`/`not_in_folder`, and unused Bot entries in `lang/ko.txt`); `Icon::Bot` now serves `New session` (M33-P67).

0.0.45: Korean translations for the 3-tab Dashboard (`Decisions`, `Search`), Decision Analytics (`Daily`/`Weekly`/`Monthly`/`Total`, `Manual`, `Auto N (since HH:MM)`, `Auto 0 (Attended)`, `Details`), and Indexed Conversation Reports (`Search words...`, top folders, sayings) (M33-P66).

0.0.44: Korean translations for inline image paste, disk-full (`ENOSPC`) saving notices, and metadata hover card (`Click to open`) (M33-P65).

0.0.43: Words for `project_exists` and Korean translations for `session.move` (`Move to folder...`), `project.migrate` (`Migrate project...`, dry-run preview, blockers, and summaries), and exact local `Last spoken:` timestamps on archived chat hover cards (M33-P63).

0.0.42: The Korean of agy that goes on in a short context, of what goes on and what is lost, of a change that waits for an answer, of a conversation that is being shortened, and of one that could not be; the words for the code `not_shortened` (M36-P08).

0.0.41: Korean translations for stopping a working session to archive it (`Archive (stops current work)`, `Archive session`, `Stop the work of {} and archive it?`, `Y  stop and archive`, and the read-only note) (M33-P62).

0.0.40: The Korean of the context of a session in the box of a tab and of a card (with or without `since`), and of a hit in a sub-agent of it (M33-P59). A fill that is not known is said as such (`Context fill not known yet`).

0.0.39: `Lang::short`, a name for a place too narrow for the whole one; `Action::LanguageBox` and `Action::LanguageItem` in place of `Action::WindowMax`, and the Korean of the box (M33-P61).

0.0.38: `Icon::ChatEvents`, a solid speech bubble with `[-]` cut out of it, and the Korean of the button that has it, while the internal events are shown (M33-P60).

0.0.37: The Korean of what goes on and what ends with Exit and Continue of Claude, and of an emptying that is not confirmed (M36-P02).

0.0.36: The Korean of the sorts of a conversation in the word search, of why a hit cannot be opened, and of what stays searchable when an account is removed (M33-P52).

0.0.35: words for the setting of the skills and connectors of claude.ai (M33-P58).

0.0.33: words for the install of a program, the index of conversations and what Windows does not have (M34).

0.0.32: words for the options of an answered card that were not chosen (M33-P46).

0.0.30: The sentence for a computer that cannot run the helper program of Lico (`remote_unsupported`, which was `remote_python_missing`) (M33-P44). Words for eleven more codes of the browser, the terminals and the clipboard.

0.0.29: The Korean of the box with the last words of a conversation (M33-P39).

0.0.28: `Controls::note`, `note_at` and `hit_box_at`: what the pointer is on, for the box that says it; the Korean of its lines (M33-P37).

0.0.27: The Korean of `Read on` is gone with the button: a long card is scrolled (M33-P36).

0.0.26: `theme::ALIKE` has a second pair, the sky blue and its ink (M33-P35).

0.0.25: `Action::StepBack`, and the Korean of the button `Back` in place of the lines that named the key Esc (M33-P31).

0.0.24: The Korean of the screen where a key is added or renewed (M33-P29).

0.0.23: The Korean text of a conversation that waits for a limit (M33-P23).

0.0.22: The Korean texts of the tab `Usage` of the Dashboard (M33-P21).

0.0.21: The Korean text of `Run in a terminal`, of a file that does not run any more, and of the row that keeps a name for the project (M33-P20).

0.0.20: The Korean text of the switch for long conversations; the text of `Esc stop` left the line of the keys (M33-P17).

0.0.19: The Korean text of the line about the Chrome of the person, of the button "Open in your own browser" and of the sentence about a refused sign-in (M33-P16).

0.0.18: The picture of a telephone; a press on the Call tab, on a call and on a name in its column; two colours that are the same in both looks (M33-P15).

0.0.17: The test of the light colours names the new bands (M33-P14).

0.0.16: The Korean text of the line of the menu that opens the calls of a session (M33-P11).

0.0.15: The Korean texts of the dialog Reset session (M33-P09).

0.0.14: The words of `chain_depth` are gone, and the texts of a hang-up say what it does (M33-P08).

0.0.13: Two Korean texts that no window says any more are gone (M33-P07).

0.0.12: `lang`: the language of the window's own words, English or Korean, by the tables `lang/en.txt` and `lang/ko.txt`; `Controls::label`, `width` and `text` measure and draw the text of the language (M33-P06).

0.0.11: `words`: the plain words for each code that the host answers with (M33-P04).

0.0.10: `Dress`, `Controls::dressed` and `dressed_width`, letters that are bold, italic or larger; `FileSpot::Shape` and `FileSpot::Link` (M33).

0.0.9: Eight icons of the files window, `Action::Files` and `FileSpot` (M32).

0.0.8: `look`, the person's own colours, asked by `tone` and `tone_ink` before the theme (M31-P20).

0.0.7: `Action::Context` (M31-P07v).
