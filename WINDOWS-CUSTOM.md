# BUA Dive Custom for Windows x64

This independent build is based on [BUA Dive 5.0.0](https://github.com/AliSharjeell/BUADive/tree/41921bade7799797083c48477cfa0d583509f861).
The app runs directly as `buadive.exe`. To install it for the current user, run
`BUA-Dive-Setup.exe`. Both are built from the same executable. Setup is selected
by filename. Keep that name when saving the installer. Builds are unsigned.

## Bengali speech

Choose **Settings → Voice → Speech model → TinyASR Bengali (~35 MB, Fast CPU)**.
The first selection downloads the pinned [Bengali and Silero files](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models)
to `%LOCALAPPDATA%\BUADive-Computer\voice-0.6\tinyasr\`.
The app checks both files before use. Select Retry if a download fails.
Recognition runs on the CPU without a separate speech runtime. The selected
LLM provider still receives text and may require a network connection.
The existing model choices and provider settings are retained.

## Windows controls

| Action | Default |
| --- | --- |
| Start or stop listening | Alt+Shift+Space |
| Mute or unmute the mic | Ctrl+Shift+M |
| Hide or show the notch | Ctrl+Shift+H |
| Move the notch | Hold Alt while dragging it |

Mute suspends capture without stopping a running task. Resume to continue
the same listening session. Use the microphone button next to the notch or
the tray menu. A red crossed-out microphone indicates manual mute.
Hiding the overlay leaves the app and microphone state unchanged. Hover and
click × to hide it, then use the shortcut or tray to restore it. Settings →
Controls lets you change the mute shortcut or reset the saved position.

## Source and licenses

BUA Dive is distributed under the MIT license in LICENSE.
[TinyASR](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84)
and the Bengali model are licensed under Apache 2.0. See TinyASR-LICENSE.txt.
[Silero VAD](https://github.com/snakers4/silero-vad) is MIT licensed.
Speech weights are retrieved on demand and are not bundled in the executable.
The custom Windows workflow publishes unsigned builds in [this repository](https://github.com/asifur75/random/releases).
