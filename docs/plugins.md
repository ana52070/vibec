# Write a Vibec plugin

[简体中文](插件开发.md)

A plugin is a folder: one `plugin.json` plus ordinary web pages and scripts. Nothing to compile, no tools to install.

It can add four things to Vibec: **panels** on the right or at the bottom, **commands** in the command palette, **settings** on the settings page, and whole colour **themes**.

[`examples/plugins/todo-list`](../examples/plugins/todo-list) is a complete example that uses all four, plus a background script.

## Five-minute start

1. Make a folder called `hello` with three files.

   `plugin.json`:

   ```json
   {
     "id": "me.hello",
     "name": "Hello",
     "description": "My first plugin",
     "version": "1.0.0",
     "permissions": ["project.read"],
     "contributes": {
       "panels": [{ "id": "main", "title": "Hello", "page": "index.html", "where": "side" }]
     }
   }
   ```

   `index.html`:

   ```html
   <!doctype html>
   <meta charset="utf-8">
   <link rel="stylesheet" href="/_vibec/ui.css">
   <script src="/_vibec/sdk.js"></script>
   <h1 id="name"></h1>
   <script type="module" src="index.js"></script>
   ```

   `index.js`:

   ```js
   const info = await vibec.project.info();
   document.getElementById('name').textContent = info ? info.name : 'No project open';
   ```

2. In Vibec open **Settings → Plugins → Install a plugin → From a folder** and pick `hello`.
3. A new icon appears in the bar on the right. Click it to see your page.

After changing the code, install from the folder again.

## What a plugin can touch

Every page runs in its own sandbox. It cannot reach Vibec's interface, files on the computer, or system commands. Everything goes through the global `vibec` object, and only what the user agreed to is allowed.

That brings a few limits:

- Scripts and styles must be separate files inside the plugin. Inline scripts and scripts loaded from the web do not run.
- There is no `localStorage` and there are no cookies. Use `vibec.storage`.
- To use the network, declare a `net:` permission. Only the declared addresses can be reached.

## plugin.json

| Field | Meaning |
|---|---|
| `id` | Required. `author.name`: lowercase letters, digits, dots and hyphens. Do not change it after publishing |
| `name`, `description` | Required. Plain text, or `{"zh": "…", "en": "…"}`. Every title shown to people can be written this way |
| `version` | Required, such as `1.2.0` |
| `vibec` | The Vibec version it needs, such as `>=1.0.0` |
| `author`, `homepage` | Author name and home page (`https://`) |
| `icon` | An image inside the plugin. A 16×16 SVG works best |
| `main` | Background script. Runs as long as the plugin is on, with no interface |
| `permissions` | The permissions it needs, listed below |
| `contributes` | What it adds to the interface |

### Permissions

The user sees each one when installing, so ask only for what you use. If an update adds a permission, the user is asked again.

| Permission | Allows |
|---|---|
| `project.read` | Read files in the project |
| `project.write` | Change files in the project |
| `git.read` | See status, history and diffs |
| `canvas.read` | See the canvas |
| `issues.read` | See issues and PRs |
| `terminal` | Open a terminal and run programs |
| `clipboard.write` | Write to the clipboard |
| `net:https://api.example.com` | Reach this address with `fetch` |

### contributes

```json
{
  "panels": [{ "id": "main", "title": "Title", "page": "index.html", "where": "side" }],
  "commands": [{ "id": "run", "title": "Run it", "key": "Ctrl+Alt+R" }],
  "settings": [
    { "id": "words", "title": "Words to find", "type": "string", "default": "TODO" },
    { "id": "max", "title": "At most", "type": "number", "default": 50, "min": 1, "max": 500 },
    { "id": "auto", "title": "Refresh automatically", "type": "boolean", "default": true },
    { "id": "sort", "title": "Sort by", "type": "select", "default": "file",
      "options": [{ "value": "file", "title": "File" }, { "value": "word", "title": "Word" }] }
  ],
  "themes": [{ "id": "forest", "title": "Forest", "base": "light", "vars": { "frame": "#eff4ef", "accent": "#2f7d46" } }]
}
```

- `where` for a panel: `side` is on the right, `bottom` sits next to the terminals. Each panel gets an "open" command automatically.
- `key` for a command is the default shortcut. If it is already taken it stays empty; the user can change it in Settings.
- Settings show up on the plugin page. The plugin is told as soon as one changes.
- `base` for a theme is `light` or `dark`; write only the variables you change. Common ones in `vars`: `frame` (the outer frame), `frame-hi`, `frame-cur`, `seg`, `edge`, `accent`, `accent-bg`. `code` changes code colours: `keyword`, `control`, `type`, `function`, `string`, `number`, `comment`, `variable`, `macro`.

## API

Load `/_vibec/sdk.js` first, then use the global `vibec`. Apart from listeners such as `on`, every call returns a Promise and throws when the permission is missing or something goes wrong.

| Call | Permission | Meaning |
|---|---|---|
| `vibec.ready` | | Resolves to `{id, version, lang, theme}` |
| `ui.toast(text, {bad})` | | Show a short message at the top |
| `ui.openPanel(panelId)` | | Open one of your panels |
| `ui.openFile(path, line)` | | Open a file in the editor |
| `ui.openFunction(functionId)` | | Go to a function on the canvas |
| `project.info()` | `project.read` | `{name, root, branch, isGit}`, or `null` when no project is open |
| `project.files()` | `project.read` | Relative paths of all files |
| `project.read(path)` | `project.read` | `{text, hash, encoding}` |
| `project.write(path, text, hash)` | `project.write` | Pass the `hash` you read. If someone changed the file meanwhile, the call fails instead of overwriting |
| `project.create(path)` | `project.write` | Create an empty file |
| `git.status()` | `git.read` | Uncommitted changes |
| `git.log(count)` | `git.read` | Recent commits, 500 at most |
| `git.diff(path, from, to)` | `git.read` | Diff of one file. Without commits: the uncommitted changes |
| `canvas.get()` | `canvas.read` | The whole canvas |
| `canvas.selection()` | `canvas.read` | The selected function or step |
| `issues.list()` | `issues.read` | All issues and PRs |
| `terminal.open({program, args, cwd, title})` | `terminal` | Open a terminal tab and return its id. `cwd` is relative to the project |
| `terminal.send(id, text)` | `terminal` | Type into a terminal you opened. Enter is `\r` |
| `clipboard.write(text)` | `clipboard.write` | |
| `storage.get(key)`, `storage.set(key, value)` | | The plugin's own storage, removed when it is uninstalled |
| `settings.get(key)` | | Current value; without a key, all of them |
| `settings.onChange(fn)` | | The user changed a setting |
| `commands.on(commandId, fn)` | | The user ran a command. Put it in `main` so it works with the panel closed |

### Events

`vibec.on(name, fn)` returns a function that stops listening. Without the permission, the event never arrives.

| Name | When | Permission |
|---|---|---|
| `project` | Another project or branch was opened | `project.read` |
| `file` | Another file is being viewed; the value is its path | `project.read` |
| `git` | Uncommitted changes changed | `git.read` |
| `canvas` | The canvas changed | `canvas.read` |
| `issues` | Issues or PRs changed | `issues.read` |
| `theme` | The colour theme changed | |

## Look like Vibec

Load `/_vibec/ui.css` and buttons, inputs and tables match Vibec and follow the theme. For your own styles use these variables: `--ink` `--muted` `--faint` `--accent` `--accent-bg` `--sheet` `--wash` `--line` `--rim` `--red` `--green` `--amber` `--blue` `--purple` `--ui` `--code` `--r`.

## Share it

Zip the contents of the folder (`plugin.json` at the top level, or inside a single folder). Others install it with **From a .zip file**.

Plugins are not signed and author names are not verified, so install only what you trust.
