# WinRust mods

Mods add your own features to WinRust: hotkeys, search commands, timers, reactions to what happens on the PC, widgets on the bar, text expansions.

## Adding and removing a mod

A mod is one file in `%APPDATA%\WinRust\mods\`. Type `mods` in the search card (Alt+Space / Win+S) and choose **Mods folder** to open it.

- **Add**: put the `.rhai` or `.txt` file there. Read it first, above all a `.txt` one: its commands can start any program.
- **Turn off**: move the file out of the folder, or add `.off` to its name.
- **Remove**: delete the file. What a script mod kept for itself is in `settings\`, `data\` and `logs\` beside it.

The search card picks up changes the next time it opens; `startup` lines run when you sign in. A program a `startup` line has started keeps running until you close it.

## Writing a mod

Save a `.rhai` file in the mods folder, open the search card (Alt+Space), and the mod is loaded. Two examples are in this folder: [`pomodoro.rhai`](pomodoro.rhai) (a widget, commands, saved numbers) and [`clipboard-history.rhai`](clipboard-history.rhai) (search rows, the clipboard). Check a file from a terminal:

```powershell
& "C:\Program Files\rs-search\rs-launcher.exe" --check my-mod.rhai
```

### The language

A script mod is a `.rhai` file: the WinRust mod language, [Rhai](https://rhai.rs) with block statements on top. Line ends need no `;`.

```rust
// name: Battery guard
// author: your-github-name
// description: warns when the battery runs low, shows it on the bar
// permissions: system

every 1.min {
    if battery() < 15 { say(`Battery ${battery()}%`) }
}

widget "Battery" 30.sec { `🔋 ${battery()}%` }

hotkey "Win+Shift+B" {
    say(`Battery ${battery()}%, CPU ${cpu()}%, memory ${ram()}%`)
}
```

The head comment (`name`, `author`, `description`, `permissions`) says what the mod is; only `permissions` changes what it may do. The top level runs once when the mod loads and registers the blocks; the blocks run later.

### Blocks

| Block | Runs |
|---|---|
| `hotkey "Win+Shift+D" { ... }` | on a global shortcut |
| `command "Copy date" { ... }` | from a row in the search card (type part of the name) |
| `every 5.min { ... }` | again and again (`30.sec`, `5.min`, `2.hours`; at least 1 second) |
| `at "09:00" { ... }` | once a day at that time |
| `on window_opened(w) { ... }` | when a window appears (`w` is the window) · needs `windows` |
| `on window_focused(w) { ... }` | when another window comes to the front · needs `windows` |
| `on battery(level) { ... }` | when the battery level changes · needs `system` |
| `on clipboard(text) { ... }` | when the clipboard changes · needs `clipboard` |
| `on search_opened { ... }` | when the search card opens (Run, Win+R, does not count). The block gets nothing: not what is typed. A `say` box takes the keyboard, which closes the card |
| `on search_closed { ... }` | when the search card closes, or turns into Run |
| `widget "Name" 30.sec { "text" }` | the block's text shows on the bar, refreshed at that interval (5 s if left out) |
| `search q { [ ... ] }` | adds rows to the search card for the typed text `q`: return a string, an array of strings, or maps `#{title: "...", subtitle: "...", copy: "..."}` / `#{title: "...", open: "https://..."}` |
| `expand ";mail" { "me@example.com" }` | typing the trigger replaces it with the block's text · needs `keyboard` |

### Functions

| Function | | Permission |
|---|---|---|
| `say(text)`, `say(title, text)` | a message box | |
| `open(target)` | a web page (`https://...`), a Settings page (`ms-settings:...`), a shell folder (`shell:Downloads`, a name only), a folder or a safe document/media file. Never a program, installer or script: returns `false`. When a mod also declares `clipboard`, `windows`, `system` or `net:`, web URLs must be `https://` to a host listed in `net:` | |
| `now()`, `today()`, `time()` | `"2026-11-29 12:34:56"`, `"2026-11-29"`, `"12:34"` | |
| `setting(key, default)` | a value the user can change: they are in `settings\<mod>.ini` in the mods folder. It comes back as the kind of value `default` is: a number, `true` / `false`, an array or a map, else text. So compare it with `5` or `true`, not with `"5"` or `"true"`. Where a number or `true` / `false` is expected and the user wrote something else, it stays text | |
| `save(key, value)`, `load(key, default)` | the mod's own memory, kept between restarts; `load` goes by the kind of `default` too | |
| `print(x)` | a line in the mod's log | |
| `copy(text)`, `paste()` | the clipboard | `clipboard` |
| `windows()`, `active()` | the open windows / the one in front: `w.title`, `w.app` (`"chrome"`), `w.pid` | `windows` |
| `w.focus()`, `w.close()`, `w.minimize()`, `w.maximize()`, `w.restore()` | | `windows` |
| `w.snap("left")` | `left`, `right`, `top`, `bottom`, `full` of its screen | `windows` |
| `w.move(x, y, width, height)` | | `windows` |
| `cpu()`, `ram()`, `battery()` | percent (battery `-1` without one) | `system` |
| `play_pause()`, `next_track()`, `previous_track()`, `volume_up()`, `volume_down()`, `mute()` | | `system` |
| `keys("Ctrl+V")` | presses a combo | `keyboard` |
| `type(text)` | types text into the window in front | `keyboard` |
| `fetch(url)` | the text of an https page, only from hosts in the permission (redirects are not followed); `parse_json(text)` turns JSON into a map | `net:host` |

Everything else is plain Rhai: `let`, `if`, `for`, `while`, functions (`fn name(x) { ... }`), strings (`` `text ${expr}` ``), numbers, arrays, maps.

### Permissions

```rust
// permissions: clipboard, windows, system, keyboard, net:api.open-meteo.com api.github.com
```

Without a permission its functions stop the block with a clear error.

What a script mod can never do: start programs, read or write files (beyond its own settings, memory and log), load other code, reach hosts it did not declare, run as administrator. A runaway loop is stopped.

### Errors

Errors name the line and, for a typo, the function you probably meant (`line 4: unknown function cpy — did you mean copy?`). They go to the mod's log (`logs\<mod>.log` in the mods folder), a failing hotkey or command also says so on screen.

## Command mods (`.txt`)

The simple older format, one line per feature:

```text
hotkey Win+Shift+T = wt.exe
command Restart Explorer = taskkill /f /im explorer.exe
startup Clipboard tool = ditto.exe
```

Commands run like the Run box (Win+R) with your normal rights: unlike scripts they can start any program.

Key names (both formats): modifiers `Win`, `Ctrl`, `Alt`, `Shift` (at least one for a hotkey), then a letter, a digit, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Esc`, arrows, `Home`, `End`, `Insert`, `Delete`. A combo another program already holds is skipped.
