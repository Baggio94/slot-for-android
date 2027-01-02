# SleepManager status indicator interoperability

SleepManager 0.7.3 and later expose a read-only status API at
`content://com.med.sleepmanager.status` using
`ContentResolver.call(uri, "status", null, null)`.

Response key `status` is a JSON object string, for example:

```json
{"apiVersion":1,"enabled":true,"serviceRunning":true}
```

Slot displays the SleepManager status indicator as
**running** only when both `enabled` and `serviceRunning` are true.
A configured-on but non-running service displays stopped (it is not operating).
Apps installed without the v1 provider, including stable SleepManager 0.7.2,
retain the previous **best-effort** Android 12 service enumeration fallback.
Unknown API responses never silently disable SleepManager.

The status provider is read-only and cannot toggle the manager. Slot listens
for `ContentObserver` notifications while the shelf is visible/active,
resumes with a fresh status query and executes provider calls on its existing
low-priority worker. No synchronous IPC is done on the UI/GL render thread.
The integration does not require a foreground service or a control API.

## The other way: what slot. still has to send or fetch

SleepManager turns the Wi-Fi off once the screen is. It asks slot. first, at
`content://<slot. package>.sleep` (`SleepWork.kt`), with the same
`ContentResolver.call(uri, "status", null, null)`:

```json
{"apiVersion":1,"busy":true,"work":["save"]}
```

| `work` | What slot. is doing |
| --- | --- |
| `save` | a save or a state is on its way to the player's RomM server |
| `achievements` | unlocks are being sent to RetroAchievements |
| `cache` | games and badges are being fetched for RetroAchievements offline |
| `download` | games or HD textures are being downloaded |

- `busy` is true only for work that can go on: false without a network, after a
  failure, and while RetroAchievements' quota is used up. A RomM server at home
  needs no internet.
- `save` is announced as soon as slot. is paused with a game open, before the
  save is written, and lasts until the server has it.
- slot. calls `notifyChange` on that address each time the answer changes, after
  the new one can be read, and stays awake two seconds for it.
- The key `alive` holds a `Binder`, the same one while slot. runs: Android tells
  SleepManager when slot. stops.
- The answer comes from memory. When the call starts slot., nothing else starts
  and it is not busy.
- Never a game, a server's address or an account.
