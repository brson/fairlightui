# Text entry

A plan, and how far it has got: [What is built](#what-is-built) says which
of it exists. Before it, the toolkit had no keyboard input at all, and
`text_field` was an accessibility role and nothing more. What it built on:
the shaper records, for every glyph, the byte in the text it came from
(`PlacedGlyph::cluster`), which is what placing a caret and hitting between
characters need; and a document's values include strings.

## What is built

The first slice, on the desktop viewer: a `field` element typed into.

- **Editing** is `fairlightui_core::edit::TextEdit`: a caret and an anchor
  on grapheme boundaries (`unicode-segmentation`), moves and deletes by
  grapheme and by word, select word and all, cut, and undo and redo with a
  run of typing as one step.
- **Keys** are `KeyPress { key: KeyName, mods }`, apart from the text they
  type, which comes as a string.
- **The router** keeps the focused field's `TextEdit` (`Ui::focused`), takes
  `Ui::key` and `Ui::text`, writes `Action::SetText` live or on commit, and
  reaches the clipboard through the `Clipboard` trait. A click focuses and
  places the caret, a drag selects, a double click selects a word, a triple
  the line; Enter or a click elsewhere commits, Escape reverts, Tab moves on.
  `Action` is no longer `Copy`.
- **Where a caret can go** is in the field's semantics: `TextField` holds
  its text and a `Stop` per grapheme boundary, a byte and an x, so the
  router places a caret without shaping anything.
- **The document** measures those stops after layout, with the shaper the
  layout used, and draws the focused field's text, selection and caret
  over it, sliding the text to keep the caret in the box
  (`Document::fields`). `App::focus` is how it is told the edit, as
  `App::pointer` is told what is pressed.
- **The viewer** sends every key to a focused field, Escape and Tab and its
  own letters included, and the text winit says a key types, but none with
  Ctrl held.
- `swatches/fields.fui` has a live field and one that writes on Enter.

Not yet:

- **The system clipboard.** The editor's is its own, `LocalClipboard`, so
  cut and paste work within a window. `arboard` would be the desktop's, and
  is a new dependency with native parts: a decision. The code editor's
  example reaches the system's through `arboard`, as a dev-dependency of
  `fairlightui-editor` only, since a control that takes the keys itself
  is given a clipboard by its app rather than the router; see
  [the code editor's plan](plan-code-editor.md#editing).
- **Composition.** The viewer types what key events carry; winit's `Ime`
  events, and drawing a preedit, are next.
- **Blink.** The caret is solid.
- **Number fields** and typed values on knobs; `password`; IME hints.
- **The web, plugins and Android.** Android's keys could go to a field now,
  as plain ASCII; showing the soft keyboard when a field is focused, and
  the rest, wait on decision 1.

## What it has to do

### Desktop and mobile

- **Focus.** A click or a tap focuses a field; Tab and Shift+Tab move
  between fields; a click elsewhere, Escape or Enter takes focus away.
- **Caret.** Drawn and blinking while focused; placed by a click or tap;
  moved by the arrows, Home and End, and a word at a time with Ctrl, or Alt
  on macOS.
- **Selection.** A drag selects; Shift with a movement key extends; a
  double click selects a word, a triple click the field; typing replaces
  the selection.
- **Deleting.** Backspace and Delete, and their word forms, by grapheme
  cluster: an emoji or an accented letter is one step, never half of one.
- **Clipboard.** Cut, copy and paste.
- **Undo and redo** while the field is focused.
- **A single-line field slides its text** to keep the caret in view.
- **Composition.** Dead keys, compose sequences and CJK input methods: the
  text being composed is drawn underlined in place, and nothing is written
  until it is committed.
- **When the model is written.** On every keystroke, or on Enter and on
  losing focus. Per field: see the decisions.
- **Kinds.** Text; number, parsed, with Escape putting back a value that
  will not parse; password, drawn hidden.

### In an audio UI

Typing a value into a knob or a slider, by double-clicking it or pressing
Enter on it, is expected of a plugin. It is the same field over the
control, starting from its readout and parsed back into the parameter.

### On a phone

- **The soft keyboard.** A tap that focuses a field shows it; losing focus
  or the back gesture hides it.
- **Hints.** What kind of text it is (text, number, email, URL, password),
  and what the Enter key says (Done, Next, Search).
- **Prediction and autocorrect.** An IME reads the text around the caret,
  keeps a composing region, and replaces a word after it is typed. So the
  field's state has to be readable by the IME, not only written by it.
- **Not under the keyboard.** The keyboard's height is an inset
  (`WindowInsets.Type.ime()`), which `window.inset` could fold in; the
  focused field is scrolled into view, which scrolled boxes now allow.
- **Touch selection.** A long press selects a word, with handles to drag
  and a cut, copy and paste menu. Waits on long press, and can come later
  than the rest.

### Not at first

Multi-line editing, right-to-left and mixed-direction text, rich text.

## What the toolkit needs

- **Events.** A key (key, modifiers, pressed or released), committed text,
  and composition (the preedit and its caret). Keys and text stay apart: a
  layout or an IME decides what a key types.
- **Keyboard focus in the router**, apart from pointer gestures, and
  unowned like hover.
- **An editor for the focused field, in the router.** A copy of the text,
  the caret, the selection, the preedit and undo, held while the field is
  focused; the model is written through intents, as everything else is.
  Outside writes to the value, such as a host's automation, are ignored
  until focus leaves, which is what most toolkits do.
- **An intent for it.** `Action::SetText { id, text }`. `Action` was `Copy`
  and a string is not, so it stopped being `Copy`.
- **Semantics.** An edit-text action, the field's kind, and whether it
  writes live or on commit.
- **Shaping the router can ask.** Hitting a caret and placing one need
  glyph positions, and the router has the display list, whose text is not
  shaped until it is drawn. `TextMeasure`, which the app already measures
  with, would gain "which byte is at this x" and "where is byte n", and the
  editor would lend the router its shaper.
- **Drawing the caret, the selection and the preedit's underline.** Either
  a text command carries them and the drawing stage, which shapes anyway,
  draws them; or the document draws them from the same questions. The
  first is the likely one.
- **Blink.** A focused field asks for a frame every half second, with
  `NextFrame::After`, and none otherwise.
- **Segmentation.** `unicode-segmentation`, for grapheme and word steps.
- **Shortcuts per platform**: Cmd on macOS, Ctrl elsewhere.
- **The language.** A `text_field` element, or the role on a box, bound to
  a string slot, with a placeholder, a kind, live or on commit, and the
  IME's hints; and a typed-value field a knob can open, made from its
  readout.

## What each host can give it

Checked in the sources of the versions in the tree, and on the emulator.

### The desktop viewer

winit delivers `KeyboardInput` with the text a key types, and `Ime`
events (preedit and commit) on X11, Wayland, macOS and Windows once
`set_ime_allowed` is on, with `set_ime_cursor_area` to place the IME's
window by the caret. Everything the desktop needs.

### Plugins (baseview 0.4.2)

baseview delivers `keyboard_types::KeyboardEvent`s, and the plugin answers
each `Captured` or `Ignored`, which is whether the host also sees it. It has
no IME at all; its macOS keyboard code says it is "not based on IME". So
plain typing works where the host forwards keys, and composition does not.
Hosts differ on forwarding keys to a plugin window unless it asks for
focus, and CLAP and VST3 differ again: to be tried in Bitwig at least.

### The web

A hidden `<textarea>` that follows the focused field takes keys, `input`,
composition, paste and a phone's keyboard: a browser gives IMEs and mobile
keyboards to a real text element and to nothing else. The clipboard API is
asynchronous and asks permission.

### Android

Checked in android-activity 0.6.1 and winit 0.30.13, and on the emulator.

- **NativeActivity, which the host is now.** android-activity can show
  and hide the soft keyboard (through `InputMethodManager`), and that is
  all: its `text_input_state` returns an empty state, and
  `set_text_input_state` and `set_ime_editor_info` do nothing
  (`src/native_activity/mod.rs`). The IME sees no editor, only Android's
  fallback connection, with an input type of `TYPE_NULL`.
- **winit drops text.** winit's Android backend turns `KeyEvent`s into
  `KeyboardInput` and logs anything else, GameActivity's `TextEvent`
  included, as an unknown input event. Its `set_ime_allowed` shows or hides
  the keyboard; `set_ime_purpose` and `set_ime_cursor_area` are empty.
- **What a keyboard sends, on the emulator.** With a probe that showed
  the keyboard and logged keys, Gboard drew a plain keyboard, with no
  suggestion strip or toolbar, as it does for `TYPE_NULL`. Letters, space,
  Backspace and Enter arrived as key events with their text. An `é` from
  the long-press popup arrived as one key event with no text: Android sends
  a character that is not on a key as a key event carrying a string, and
  winit makes that a release with nothing in it. So accents, other scripts
  and, presumably, emoji are lost, and there is no prediction or
  autocorrect.
- **GameActivity has the rest.** Its `TextEvent` carries the whole text
  input state (text, selection, composing region), `set_text_input_state`
  writes it back for the IME to read, and `set_ime_editor_info` sets the
  input type and the action key. It is a Java class, from AndroidX's
  games-activity, so the APK would be built by Gradle rather than
  `cargo apk`.
- **But winit is between them.** With GameActivity, winit would still drop
  `TextEvent`. The ways round it: read `AndroidApp::text_input_state()`
  ourselves whenever winit wakes the loop, which is a poll beside winit;
  patch winit, as wgpu already is; or drive android-activity directly on
  Android and leave winit out. The last also answers the lifecycle
  leftovers in [Android](android.md#the-host), which want an event loop
  that outlives an activity, and winit gives the host little there besides
  touches and the window.
- **The keyboard covered the scene.** The insets the host reads are the
  system bars' and the cutout's; the IME's are `WindowInsets.Type.ime()`,
  one more type in the same call.

Two traps on the emulator, for trying any of this again: with the stylus
the emulated device has, Gboard answers scripted taps with a handwriting
toolbar instead of a keyboard, even in Settings, until
`adb shell settings put secure stylus_handwriting_enabled 0`; and the taps
want `adb shell input touchscreen tap`. To see a long-press popup, hold with
`input touchscreen motionevent DOWN`, then `MOVE` and `UP`.

## Decisions

1. **Android: GameActivity and Gradle, or NativeActivity and ASCII.**
   NativeActivity under winit types plain ASCII and nothing else. A real
   IME wants GameActivity, a Gradle build, and a way past winit: a poll
   beside it, a patch to it, or android-activity without it.
2. **When a field writes.** On every keystroke, on commit, or the
   document's choice per field. Likely the document's, live for text and
   on commit for numbers.
3. **Typed values on knobs and sliders**, in the first round or after.
4. **Order.** The desktop viewer first, where all of the router's and the
   editor's work can be built and tested without a window; then the web
   and plugins; then Android, after decision 1.
