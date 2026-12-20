# Records the install flow (requires v0.1 release; package name pending publish). Run from the repository root: vhs demos/install.tape
Output demos/install.gif

Set FontFamily "Geist Mono"
Set FontSize 18
Set Width 1200
Set Height 680
Set Padding 24
Set TypingSpeed 45ms
Set Theme { "background": "#050505", "foreground": "#F4F4F4", "cursor": "#5B8CFF", "black": "#050505", "blue": "#5B8CFF", "brightBlue": "#5B8CFF", "green": "#3DDC97", "red": "#FF6B6B", "yellow": "#FFB547", "magenta": "#A98BFF", "cyan": "#4FD8FF", "white": "#F4F4F4", "brightBlack": "#5E5E64" }

Type "npm i -g ezcode"
Enter
Sleep 8s

Type "ez --version"
Enter
Sleep 2s
