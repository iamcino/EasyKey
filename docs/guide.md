# EasyKey user guide

[Tiếng Việt](huong-dan.md) · **English**

[Install](#install) · [Three modes](#three-modes) · [Input methods](#input-methods) · [Fix a word](#fix-the-word-you-just-typed) · [Shortcuts](#shortcuts) · [Your own words](#your-own-words) · [Each app](#each-app) · [Convert text](#convert-text) · [Updates](#update-and-remove) · [Troubleshooting](#troubleshooting)

## Install

1. Get the setup from [Releases](https://github.com/iamcino/EasyKey/releases/latest). Most computers take `EasyKey-Setup-….exe`. Computers with an ARM chip take the one ending in `-arm64`.
2. Open the file. When Windows asks again, choose **More info**, then **Run anyway**: EasyKey signs itself and has no paid certificate, so Windows does not know its author.
3. Choose the look you like and install. The setup needs administrator rights.

EasyKey sits in the tray, next to the clock. Click its icon to change the mode, convert text or open the main window. All other settings are under **Settings** in the main window.

> [!IMPORTANT]
> A computer with **Smart App Control** on does not run self-signed software. Use [EasyKey Legacy](https://github.com/iamcino/EasyKey-Legacy) there.

### Coming from EasyKey Legacy

Open EasyKey Legacy 1.6.8 or later once. Then choose to bring your old settings in the welcome window or in Settings › System. EasyKey first shows what it will bring: the input method, the shortcut list and the choices for each app. If you change your mind, press **Undo** in the same place.

## Three modes

| Icon | Mode | For |
|:---:|---|---|
| **V** | Vietnamese | writing Vietnamese |
| **EV** | Mixed | mixing the two languages: English words stay as they are |
| **E** | English | code, or whenever you need no marks |

`Alt+Z` goes from V to EV to E. Change the keys in the main window, under **Switch keys**. Modifier keys alone work too, such as `Ctrl+Alt+Shift`.

No need for Mixed? Turn on **Only 2 modes** in Settings › Typing.

## Input methods

| To get | Telex | VNI |
|---|---|---|
| acute, grave, hook, tilde, dot | `s` `f` `r` `x` `j` | `1` `2` `3` `4` `5` |
| â, ê, ô | `aa` `ee` `oo` | `a6` `e6` `o6` |
| ơ, ư | `ow` `uw` | `o7` `u7` |
| ă | `aw` | `a8` |
| đ | `dd` | `d9` |
| take the tone away | `z` | `0` |

A mark can come at the end of the word or inside it: `tieengs` and `tieesng` both give **tiếng**. Simple Telex types like Telex for now.

In Settings › Typing:

- **Smart typing** (on): adds marks only to valid words.
- **Correct the word before once it is clear** (on, under Words): `its khi` becomes **ít khi**.
- **Modern marks**: hoà, thuý in place of hòa, thúy.
- **Free mark placement**: type the mark key anywhere in the word.

## Fix the word you just typed

- `Esc` puts back the keys you typed: **việt** becomes `vieetj`. It still works right after the space.
- `Backspace` deletes one letter at a time. Go on typing and the marks land where they should.
- After a wrong tone, type the right one: `caafns` gives **cấn**. This works in a finished word too: put the caret at its end and type another tone.
- Type a mark key twice to take the mark away: `mass` gives **mas**.

## Shortcuts

Add short forms in Settings › Shortcuts › **Shortcut list**, such as `ko` for **không**. Type the short form, then a space, Enter or a punctuation mark. Brackets and underscores around it stay: `{ko}` gives **{không}**. A short form may hold signs itself, such as `k/c`.

- **Save** and **Load** take the list to another computer. The file is plain text with one entry on each line: `ko:không`.
- **Match the capitalization**: `Ko` gives **Không**, `KO` gives **KHÔNG**.
- **Quick typing**, first and last consonants: `cc` gives **ch**, `f` gives **ph**, `g` at the end gives **ng**. These three are off at first.

## Your own words

EasyKey cannot know your names and jargon. Open **Your own word list** and choose for each word:

- **As typed**: always stays as it is, such as `iphone`.
- **Vietnamese**: always counts as Vietnamese, such as **đắk**.

**Remember words you take back with Esc** makes EasyKey prefer English for that word next time. It is off at first, and the lists stay on your computer.

To take your words to another computer choose **Save** in Settings › Words, then **Load** the file on the other one. A plain text file with one word on each line works too.

## Each app

EasyKey remembers the mode and the encoding of each app. In Settings › Apps, **Typing in now** names the app you were just using and lets you choose:

- **Type**: as usual.
- **Game**: every key goes straight to the game. Press Enter to open the chat and you can type Vietnamese; once the message is sent, EasyKey stands aside again.
- **Off**: EasyKey touches no key there.

Some password managers start as **Off**, a few games as **Game**.

## Convert text

Open **Convert text** from the tray or the main window and paste the old text. EasyKey finds out if it is TCVN3, VNI Windows or combining Unicode, and turns it into the encoding you choose. It can also change capitals or remove the marks.

If you do this often, set **Convert keys** in Settings › Typing: copy, press the keys, paste.

## Update and remove

EasyKey looks for a new version when it starts and every 6 hours. When there is one, the tray icon shows an arrow. Click **Update** in the main window, or right-click the tray icon and choose **Update to** that version. **Check for updates** in the same menu looks at once. Nothing is installed until you click. You can turn this off in Settings › System.

To leave it all to EasyKey, turn on **Install updates automatically** there. Windows asks for permission once. After that, new versions install while you are not using the PC.

Remove EasyKey in the apps list of Windows. Your settings and shortcuts stay unless you choose to delete them.

## Troubleshooting

| You see | Try |
|---|---|
| No marks in one app | Look at **Typing in now** in Settings › Apps: it names the reason |
| No marks in apps that run as administrator | Turn on **Run as administrator** in Settings › System |
| No marks anywhere | Close EasyKey Legacy: EasyKey stands aside while Legacy runs |
| An update does not work | Read the reason in Settings › System and choose **Try again**, or **Open the page** to download with the browser. Details are in `%LOCALAPPDATA%\EasyKey\update.log` and `%ProgramFiles%\EasyKey\update.log` |
| Marks come out twice | Close other Vietnamese keyboards, such as UniKey or EVKey |
| Strange letters in an old program | Choose the encoding of its font: TCVN3 for `.VnTime`, VNI Windows for `VNI-Times` |
| An English word keeps getting marks | Press `Esc` right after it, or add it to your own words **As typed** |

Still not right? [Tell us](https://github.com/iamcino/EasyKey/issues): the keys you typed, the word you wanted, the word you got, and the name of the app.
