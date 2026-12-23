; Clip That — NSIS Installer Hooks
; 1. Prevents multiple setup.exe instances from running simultaneously via a named Windows Mutex.
; 2. Cleanly closes any running Clip That instance (including System Tray-only processes and child FFmpeg)
;    before updating files on disk.

!macro NSIS_HOOK_PREINSTALL
  System::Call 'kernel32::CreateMutex(p 0, i 1, t "Local\ClipThat_Setup_Installer_Mutex") p .r1 ?e'
  Pop $R0
  IntCmp $R0 183 clipthat_mutex_exists clipthat_mutex_ok clipthat_mutex_ok

clipthat_mutex_exists:
  IfSilent clipthat_mutex_abort
  MessageBox MB_OK|MB_ICONEXCLAMATION "Une autre instance de l'installeur Clip That est déjà en cours d'exécution."
clipthat_mutex_abort:
  Abort

clipthat_mutex_ok:
  ; Gracefully close running Clip That (and any child capture processes), then force if still alive in Tray
  nsExec::ExecToStack 'taskkill /T /IM clipthat-desktop.exe'
  Pop $0
  Pop $1
  Sleep 700
  nsExec::ExecToStack 'taskkill /F /T /IM clipthat-desktop.exe'
  Pop $0
  Pop $1
  Sleep 400
!macroend
