# Calls

Credits: the meetings are [MeetCraft](https://github.com/libr3andr3/meetcraft) by yaya.tech, see [ATTRIBUTION.md](../ATTRIBUTION.md).

The **Calls** page starts and joins meetings on a meeting server, which one person in the group runs. It is a separate program from [our MeetCraft fork](https://github.com/sandraschi/meetcraft):

```powershell
cargo run --release -p meetcraft-server -- --bind 192.168.1.20:7400
```

Put that address in **Settings** on the Calls page, choose **New meeting**, and send the invitation. People without CommsCraft join in a browser. The app itself opens no port; the server does (7400, 7401 UDP, 7443). On the plain port the passcode travels unencrypted, so keep to a network you trust, or follow the fork's README for the internet.

## What works and what does not

- Works: sound, cameras of others, chat, raised hands, waiting room, sharing a screen or a window, guests in a browser.
- No echo cancellation: use headphones.
- On Windows your own camera and remote control are missing.
- Not available on macOS.
- The texts inside the meeting view are English only.
- Two people meeting over a server is tested in one process. A call between two computers has not been tried yet.
