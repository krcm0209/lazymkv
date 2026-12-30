# Java

Some Blu-ray discs carry small programs for their menus, and MakeMKV needs Java to read such discs completely.
You don't have to install it: lazymkv works without Java, and only tells you that it is missing.

## Install it

The Java to use is called Eclipse Temurin 8. It is free.

1. Open the [Java 8 download page on adoptium.net](https://adoptium.net/temurin/releases/?version=8).
2. Download the file for Windows, 64-bit (also called "x64"), whose name ends in ".msi". If the page offers both
   "JDK" and "JRE", take "JDK".
3. Open the downloaded file and follow the installer. Change nothing in it: keep its choices and its folder as they are.
4. Go back to lazymkv and choose "Check again".

## If something goes wrong

**The page looks different.** Look for these four things: version 8, Windows, 64-bit (x64) and a file ending in ".msi".

**You already have another Java.** You can still install this one. Afterwards, Windows uses it to open ".jar" files.

**lazymkv still finds no Java.** Check that you took version 8 and the 64-bit file. Then restart your PC and choose
"Check again".

Last checked on 30 December 2026.
