; Run after the files are in place.
; Euterpe is offered for sound files under "Open with" and in the default apps of the system. Nothing that is set there now is changed.
!macro EuterpeSound EXT
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "Euterpe.Sound" ""
  WriteRegStr HKCU "Software\Euterpe\Capabilities\FileAssociations" ".${EXT}" "Euterpe.Sound"
!macroend
!macro EuterpeSilent EXT
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "Euterpe.Sound"
!macroend
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Classes\Euterpe.Sound" "" "Euterpe"
  WriteRegStr HKCU "Software\Classes\Euterpe.Sound\DefaultIcon" "" "$INSTDIR\euterpe.exe,0"
  WriteRegStr HKCU "Software\Classes\Euterpe.Sound\shell\open\command" "" '"$INSTDIR\euterpe.exe" "%1"'
  WriteRegStr HKCU "Software\Euterpe\Capabilities" "ApplicationName" "Euterpe"
  WriteRegStr HKCU "Software\Euterpe\Capabilities" "ApplicationDescription" "Euterpe"
  WriteRegStr HKCU "Software\RegisteredApplications" "Euterpe" "Software\Euterpe\Capabilities"
  !insertmacro EuterpeSound mp3
  !insertmacro EuterpeSound m4a
  !insertmacro EuterpeSound m4b
  !insertmacro EuterpeSound aac
  !insertmacro EuterpeSound flac
  !insertmacro EuterpeSound wav
  !insertmacro EuterpeSound ogg
  !insertmacro EuterpeSound oga
  !insertmacro EuterpeSound opus
  !insertmacro EuterpeSound weba
  !insertmacro EuterpeSound mka
  !insertmacro EuterpeSound aif
  !insertmacro EuterpeSound aiff
  !insertmacro EuterpeSound caf
  ; Tell the shell that icons and kinds of files may have changed, so an update does not keep showing the earlier ones.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro EuterpeSilent mp3
  !insertmacro EuterpeSilent m4a
  !insertmacro EuterpeSilent m4b
  !insertmacro EuterpeSilent aac
  !insertmacro EuterpeSilent flac
  !insertmacro EuterpeSilent wav
  !insertmacro EuterpeSilent ogg
  !insertmacro EuterpeSilent oga
  !insertmacro EuterpeSilent opus
  !insertmacro EuterpeSilent weba
  !insertmacro EuterpeSilent mka
  !insertmacro EuterpeSilent aif
  !insertmacro EuterpeSilent aiff
  !insertmacro EuterpeSilent caf
  DeleteRegKey HKCU "Software\Classes\Euterpe.Sound"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Euterpe"
  DeleteRegKey HKCU "Software\Euterpe\Capabilities"
  DeleteRegKey /ifempty HKCU "Software\Euterpe"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
