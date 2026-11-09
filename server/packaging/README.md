# Starting the server on boot

The server can run as a system service, so it starts when the computer does and comes back after a crash ([SRV-016](../../backlog/server.md#srv-e02--foundations)). Each system has its own kind of service, and `mp-server` sets up the right one.

## The short way

1. Put the program somewhere lasting, such as `/usr/local/bin/mp-server`. The service runs it from where it is when you install, so a build folder is a poor place.
2. Look at what it will do: `mp-server service install --dry-run`. It shows every step and every file, and changes nothing.
3. Install: `sudo mp-server service install`. On Windows, run `mp-server service install` from PowerShell opened with "Run as administrator".
4. Remove it later with `sudo mp-server service uninstall`. Your data is kept.

Install always lists its steps before it takes any. Without administrator rights it stops with a plain message and changes nothing. It never raises its own rights: you choose to, with `sudo` or an administrator window.

Add `--config FILE` to install if you use a config file. The service user has to be able to read it. The data folder is always the system's usual one, shown below. `--data-dir` sets it on the command line, and the installed file can be edited to change it.

The first start writes a one-time setup code into the data folder. The install message says how to read it.

## Linux (systemd)

What install does:

- Makes a system user called `mp-server`, with no password and no shell, using `systemd-sysusers` and [`linux/mp-server.sysusers.conf`](linux/mp-server.sysusers.conf).
- Writes [`linux/mp-server.service`](linux/mp-server.service) to `/etc/systemd/system/`, then enables and starts it.
- systemd makes the data folder, `/var/lib/mp-server`, owned by that user and closed to everyone else.

The unit restarts the server if it stops with an error. It's hardened: the server can read the whole system, because your media can be anywhere, but it can write only its data folder, and it can never gain rights.

The `mp-server` user has to be able to read your media. If it can't, add it to a group that can, such as `sudo usermod -aG media mp-server`, or make the folders readable. Hardware video encoding needs the `render` and `video` groups in the same way.

Logs: `journalctl -u mp-server`.

To install by hand, copy the two files to `/etc/sysusers.d/mp-server.conf` and `/etc/systemd/system/mp-server.service`, change the program's path in `ExecStart` if it isn't in `/usr/local/bin`, then run `sudo systemd-sysusers`, `sudo systemctl daemon-reload` and `sudo systemctl enable --now mp-server`.

## macOS (launchd)

What install does:

- Makes `/Library/Application Support/mp-server` for the data and `/Library/Logs/mp-server` for the log, both owned by the account the server runs as.
- Writes [`macos/local.mp-server.plist`](macos/local.mp-server.plist) to `/Library/LaunchDaemons/` and loads it.

It's a daemon, so it starts at boot before anyone signs in. A daemon also doesn't get the Local Network prompt ([macos.md](../../engineering/surfaces/macos.md)). It runs as an ordinary account, never as root: the one that ran `sudo`, or the one you name with `--user NAME`. That account needs to be able to read your media. launchd restarts the server if it stops with an error.

Logs: `/Library/Logs/mp-server/server.log`.

To install by hand, replace `YOUR-ACCOUNT` in the file with the account's short name, and the program's path if it isn't in `/usr/local/bin`. Make the two folders and give them to that account with `chown`. Then copy the file to `/Library/LaunchDaemons/` and run `sudo launchctl bootstrap system /Library/LaunchDaemons/local.mp-server.plist`.

## Windows (service)

What install does:

- Makes `C:\ProgramData\mp-server` for the data, and uses `icacls` so only the service, the system and administrators can open it.
- Registers the Windows service `mp-server`, shown as "Media server" in the Services window. It starts on boot and runs as `LocalService`, Windows' own low-rights account for services.
- Tells Windows to restart it if it stops with an error, then starts it.

Stopping the service from the Services window, or shutting the computer down, stops the server the same way Ctrl-C does: open connections get a few seconds, and the database is closed.

`LocalService` has to be able to read your media. If your films are in your own user folder, give it read access in the folder's Properties, Security tab, or pick another account for the service in the Services window.

Logs: `C:\ProgramData\mp-server\server.log`.

There's no file to copy on Windows. To register it by hand, from an administrator PowerShell:

```powershell
sc.exe create mp-server binPath= "\"C:\Program Files\mp-server\mp-server.exe\" service run --data-dir C:\ProgramData\mp-server" start= auto obj= "NT AUTHORITY\LocalService" DisplayName= "Media server"
sc.exe failure mp-server reset= 86400 actions= restart/5000/restart/5000/restart/5000
sc.exe start mp-server
```

## Checking that it starts on boot

CI can't restart a computer, so this is checked by hand. On each system:

1. Install the service.
2. Restart the computer, wait a minute, then sign in.
3. Check it's running: `systemctl status mp-server` says "active (running)" with a start time from before you signed in; `sudo launchctl print system/local.mp-server` says "state = running"; the Services window shows "Running".
4. Open `http://127.0.0.1:8096` on that computer. The setup page, or the sign-in page after setup, means the server is up.
5. Stop it (`sudo systemctl stop mp-server`, `sudo launchctl kill TERM system/local.mp-server`, or Stop in the Services window). The log's last line should be `server stopped`.
6. Uninstall, restart again, and check the server doesn't start.

What CI does check: the files' contents, that the shipped copies match what install writes, `systemd-analyze verify` on the unit, `plutil -lint` on the macOS file, the rights check, and that a stop request closes the database cleanly.
