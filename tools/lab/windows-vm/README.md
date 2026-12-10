# The Windows test machines

VirtualBox machines for the Windows versions MDM supports besides the developer's own:
`mdm-win10`, `mdm-win7` (64-bit), `mdm-win7-x86` (32-bit) and `mdm-winsrv2022`. They run headless,
and everything goes through VirtualBox's guest control, so nothing opens on the host's screen and
the host's keyboard, mouse and clipboard are never used.

[`guest.ps1`](guest.ps1) is the one way in, the Windows twin of
[`../linux-vm/account.ps1`](../linux-vm/account.ps1). Dot-source it in PowerShell:

```powershell
. tools/lab/windows-vm/guest.ps1
$env:MDM_VM_ACCOUNT_DIR = '<the folder with the machines'' account files>'   # same call as below
try {
    $wasRunning = Start-WinGuest mdm-win10 -CpuCap 40        # headless, CPU cap, waits for an answer
    $r = Invoke-WinGuest mdm-win10 'C:\Windows\System32\cmd.exe' '/c', 'ver'
    $r.ExitCode; $r.StdOut; $r.StdErr
    Copy-ToWinGuest mdm-win10 C:\some\probe.ps1 'C:\lab'
    Copy-FromWinGuest mdm-win10 'C:\lab\result.txt' C:\some\folder
    Get-WinGuestShot mdm-win10 C:\some\folder\screen.png     # VirtualBox's view of the screen
    if (-not $wasRunning) { Stop-WinGuest mdm-win10 }        # off again if it was off
} finally {
    Remove-Item Env:\MDM_VM_ACCOUNT_DIR -ErrorAction SilentlyContinue
}
```

| Function | What it does |
|---|---|
| `Start-WinGuest <vm> -CpuCap <percent>` | Starts the machine headless, sets the CPU cap (VirtualBox forgets it at every start) and waits until a command run in the guest answers. Returns whether it was already running. |
| `Invoke-WinGuest <vm> <exe> [args]` | Runs one program (full guest path) as the account's user, waits, returns `ExitCode`, `Status`, `StdOut`, `StdErr` (and VBoxManage's own `VBoxExitCode`). `-TimeoutSec` (default 600) stops it in the guest; `Status` then says `timed out`. |
| `Copy-ToWinGuest <vm> <host files> <guest folder>` | Copies files in, one by one; the guest folder is made if missing. |
| `Copy-FromWinGuest <vm> <guest files> <host folder>` | Copies files (full guest paths) out. |
| `Get-WinGuestShot <vm> <file.png>` | VirtualBox's screenshot of the machine's screen (lags; the sign-in screen when nobody is signed in). |
| `Stop-WinGuest <vm>` | Shuts Windows down from inside, then tries the ACPI button, and powers off hard only as the last resort (it says which one worked). |

## The account

The folder in `MDM_VM_ACCOUNT_DIR` holds one file per machine, `<vm>.txt`, with a `user: <name>`
line (the user defaults to `mdmtest`) and a `password: <word>` line. Only `guest.ps1` reads it:

- The password is never printed, and neither is anything derived from it (its length or shape).
- It never goes on a command line, where the host's or the guest's process list would show it,
  and never into the environment. VBoxManage reads it with `--passwordfile`, from a file in a
  folder of the call's own (`%TEMP%\mdm-vm-<guid>`), which the same call removes in its `finally`.
  Each function opens and closes the account for its own call. A folder is never removed by
  anything but the call that made it: several people or agents may use the helper at once.
- A missing variable or file stops with an error that names the variable, never the folder.

Set the variable in the same PowerShell call that uses the helper, and remove it at the end.

## Rules for these machines

- One user of a machine at a time: two in one guest share its session, folders and snapshots.
- Headless only; the CPU cap after every start; off at the end if it was off.
- A program started by `Invoke-WinGuest` runs in a session of its own, without the desktop. A test
  that needs a visible window uses a scheduled task on the signed-in user's desktop.
- Each argument reaches the guest program as one argument, spaces included. Keep double quotes out
  of them anyway: put anything complicated in a script, copy it in, and run that.
- Windows PowerShell in the guest: pass `-NonInteractive -InputFormat None`, or it can wait for
  input that never comes until the timeout.
- Exit codes, as VirtualBox 7.2 reports them: the program's own from 0 to 93; 94 means 94 or
  more (VBoxManage caps it). `ExitCode` is empty when the program didn't end by itself.
- Test servers in a guest listen on 127.0.0.1 only.
