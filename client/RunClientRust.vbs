Option Explicit

Dim files, shell, projectFolder, clientExe
Set files = CreateObject("Scripting.FileSystemObject")
Set shell = CreateObject("WScript.Shell")
projectFolder = files.GetParentFolderName(WScript.ScriptFullName)
clientExe = files.BuildPath(projectFolder, "target\release\cuongbro-client.exe")

If Not files.FileExists(clientExe) Then
    MsgBox "Chua co ban build. Chay RunClientRust.bat de build game.", vbExclamation, "Ngoc Rong Chill"
    WScript.Quit 1
End If

shell.CurrentDirectory = projectFolder
shell.Run Chr(34) & clientExe & Chr(34), 1, False
