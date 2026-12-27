# 貓與滑鼠 Cat and Mouse

[English](README.md)

把滑鼠游標換成一隻貓：牠會跟著你跑，對你的操作有反應。支援 KDE Plasma、Ubuntu、Windows 與 macOS。
實際指向的位置另外有一個小圓點，所以不影響點準東西。

![貓咪走路、揮掌、打滾、頭暈、呼嚕、喵、等待，最後睡著](docs/images/demo.gif)

| 你做的事 | 貓咪的反應 |
|---|---|
| 移動游標 | 跟著走，離得遠就用跑的；越快尾巴拉得越直 |
| 按左鍵、右鍵、中鍵 | 左掌、右掌、雙掌拍下去 |
| 按住拖曳 | 抓著游標一起走 |
| 捲動 | 朝同一個方向打滾 |
| 用力來回甩動 | 頭暈跌倒 |
| 慢慢來回移動，像在撫摸 | 冒著愛心呼嚕 |
| 調整音量 | 張嘴冒出 MEOW 對話框，音量越大框越大 |
| 等待程式 | 坐著陪你等 |
| 停下來 | 坐下、偶爾伸懶腰，15 秒後睡著 |

牠不會發出聲音。每一項都可以調整或關掉：六種毛色或自訂顏色、四種畫風、大小、圓點，以及每一種反應。

![設定頁：外觀](docs/images/settings-looks.png)
![設定頁：互動](docs/images/settings-reactions.png)

遇到不適合出現貓的時候，會自動換回一般游標：螢幕鎖定、遊戲鎖住游標和全螢幕；除了 macOS，還有程式自己隱藏游標，以及改用觸控螢幕或繪圖板；
KDE 上使用取色器時也會。

## 目前狀態

| 桌面 | 狀態 |
|---|---|
| KDE Plasma 6.7 與 6.8（Wayland） | 可以使用；在 Arch Linux 上開發與測試 |
| Ubuntu 26.10：GNOME（Wayland） | 在容器裡測過，還沒有在實體電腦上用過 |
| Ubuntu 26.10：使用 X11 的桌面，例如 Xfce、MATE、Cinnamon、i3 | 在容器裡測過，還沒有在實體電腦上用過 |
| Windows 10、11 | 在 GitHub 的 Windows 測試機上測過，還沒有人在自己的電腦上用過 |
| macOS 15、26、27 | 在 GitHub 的 Mac 測試機上測過，還沒有人在自己的電腦上用過；13、14 沒有測過 |

這是新寫的軟體。KDE 版在 KWin 裡面執行，KWin 就是負責畫出整個桌面的程式。它經過仔細的測試（見[測試](#測試)），但還幾乎沒有人用過。
安裝前請先看過[桌面不正常時](#桌面不正常時)。

## 先試用，不安裝

```sh
git clone https://github.com/djhih/cat-and-mouse.git
cd cat-and-mouse
scripts/try.sh
```

這會開一個視窗，裡面是另一個獨立的 KWin，不會動到你的桌面和設定。需要 `bubblewrap` 和下面的建置工具。
它只寫入 `build-try` 和 `.sandbox-try` 這兩個資料夾，關掉視窗就結束。

試用時大力甩動，你原本桌面的「甩動游標」效果仍會把外面的箭頭放大，正式安裝後不會這樣。

## 安裝

Arch Linux：

```sh
cd packaging
makepkg -si
```

其他使用 Plasma 6.7 或 6.8 的系統，需要 CMake、extra-cmake-modules、C++ 編譯器、`rustc`，以及 KWin、Qt 6.10、KDE Frameworks 6.26 的開發檔案：

```sh
cmake -B build -DCMAKE_INSTALL_PREFIX=/usr -DBUILD_TESTING=OFF
cmake --build build
sudo cmake --install build
```

接著打開「系統設定」，搜尋「桌面效果」，勾選**貓與滑鼠**並套用。旁邊的按鈕可以打開[設定](#設定)。
想用按鍵暫時開關貓咪，在「快捷鍵」的 KWin 底下替「切換貓咪」指定一個按鍵。

**每次更新 KWin 之後都要重新建置**（`makepkg -sif`），再重新登入。KWin 只載入為同一個版本建置的效果；在那之前，你只會看到一般游標，桌面不受影響。

**移除**：先取消勾選並套用，再執行 `sudo pacman -R catandmouse`。

### Ubuntu 26.10

從[最新的發行版](https://github.com/djhih/cat-and-mouse/releases/latest)下載你的桌面用的套件，在它所在的資料夾裡安裝：

```sh
sudo apt install ./gnome-shell-extension-catandmouse_1.1.0_all.deb   # GNOME，也就是預設的桌面
sudo apt install ./catandmouse_1.1.0_amd64.deb                       # Xfce、MATE、Cinnamon、i3 等使用 X11 的桌面
```

也可以用 `dist/build.sh` 自己建置，需要 Docker，成品在 `dist/out`。

GNOME 要登出再登入，然後執行 `gnome-extensions enable catandmouse@djhih.github.io`。X11 的桌面從程式選單打開「貓與滑鼠」。
游標不見時怎麼救回、設定和限制，見[各平台的說明](docs/platforms.md)。

### Windows 與 macOS

從[最新的發行版](https://github.com/djhih/cat-and-mouse/releases/latest)下載：

- Windows：`CatAndMouse-1.1.0-windows-x64-setup.exe`，或免安裝的 `.zip`
- macOS：`CatAndMouse-1.1.0-macos.zip`，先把程式移到「應用程式」檔案夾再打開

兩者都不需要管理員權限。它們沒有數位簽章，所以第一次打開時會被系統擋下來。怎麼打開、設定和救回游標，
見[各平台的說明](docs/platforms.md#windows)。想自己建置的話，在有 Docker 的 Linux 上執行 `dist/build.sh windows`，在 Mac 上執行 `desktop/macos/bundle.sh`。

## 設定

| 桌面 | 怎麼打開 |
|---|---|
| KDE Plasma | 在「系統設定」搜尋「桌面效果」，按「貓與滑鼠」那一列的設定按鈕；或執行 `kcmshell6 kwin/effects/configs/kwin_catandmouse_config` |
| Ubuntu，GNOME | 執行 `gnome-extensions prefs catandmouse@djhih.github.io`，或用「擴充套件」程式 |
| Ubuntu，使用 X11 的桌面 | 從面板上的貓咪圖示選「設定…」，或執行 `catandmouse --settings` |
| Windows | 在時鐘旁的貓咪圖示上按右鍵，選「設定」（圖示通常收在小箭頭後面）；或再執行一次程式 |
| macOS | 按選單列上的貓咪，選「設定…」 |

「外觀」裡可以選畫風、毛色、大小和圓點。畫風有四種：貼紙、插畫、無白點（眼睛裡沒有白點）、無鼻子（沒有白點，也沒有鼻子）。
KDE 改完要按「套用」，其他桌面會立即生效。

## 桌面不正常時

這一節說的是 KDE；其他桌面見[各平台的說明](docs/platforms.md#游標不見了怎麼辦)。

桌面還能操作，或按 `Ctrl+Alt+F3` 進得了文字主控台，就登入後執行：

```sh
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects unloadEffect s catandmouse
kwriteconfig6 --file kwinrc --group Plugins --key catandmouseEnabled false
```

第一行馬上移除貓咪，第二行讓下次登入不再載入。如果第一行沒有反應，執行第二行後重新開機。

完全沒有反應時，是 KWin 卡住了，`Ctrl+Alt+F3` 也由它處理，所以同樣沒有作用：

1. 長按電源鍵關機，再開機。
2. 在登入畫面**先不要登入**，按 `Ctrl+Alt+F3`，在文字主控台登入。
3. 執行 `kwriteconfig6` 那一行，按 `Ctrl+Alt+F1` 或 `F2` 回到登入畫面，照常登入。

如果設定了自動登入，請在開機選單的核心參數最後加上 `systemd.unit=multi-user.target`，就會直接進入文字主控台。

**貓咪不再出現？** 如果 KWin 連續兩次在載入貓咪後一分鐘內當掉，貓咪會拒絕再載入，免得你一直卡在當機裡；「桌面效果」的清單裡也會找不到它。
要再試一次：

```sh
rm ~/.local/state/catandmouse-crashes
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects loadEffect s catandmouse
```

[回報問題](https://github.com/djhih/cat-and-mouse/issues)時，請附上 KWin 的版本，以及這個指令的輸出：

```sh
busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects debug ss catandmouse ""
```

## 已知限制

這一節說的是 KDE；其他桌面見[各平台的說明](docs/platforms.md#已知限制)。

- 只支援 Wayland，以及 KWin 6.7 與 6.8（用 6.7.5 和 6.8.4 測過）。之後的 KWin 若改了內部介面，程式也要跟著修改。
- 整個螢幕的截圖和錄影一定會拍到貓咪，即使選了不包含游標；只拍單一視窗則不會。
- X11 程式只傳送游標的圖片。貓咪會和你的游標主題比對來認出箭頭；程式若用了別的主題，箭頭會顯示在貓咪旁邊。
- KWin 的「隱藏游標」效果不會把貓咪藏起來。用 Deskflow、Input Leap 等工具和另一台電腦共用滑鼠時，滑鼠離開後貓咪仍會留著。
- 音量的反應要靠 Plasma 的音量提示。如果你把那個提示關掉了，就不會有 MEOW。
- 繪圖板還沒有實機測試過。

## 怎麼運作的

貓咪做什麼、長什麼樣子，都在一個用 Rust 寫的小核心裡，沒有任何相依套件：一個狀態機，加上自己的繪圖程式。專案裡沒有貓的圖檔，
每一張都是用骨架當場畫出來的，所以在任何縮放比例下都清楚。外面是一層薄薄的 C++，負責和 KWin 溝通。核心出錯時會被攔下，一般游標會回來。
架構與規則寫在 [DESIGN.md](DESIGN.md)（英文）。

![所有姿勢](docs/images/poses.png)
![所有毛色](docs/images/coats.png)

## 測試

```sh
cmake -B build && cmake --build build
ctest --test-dir build         # 動作、圖像、設定頁，以及核心自己的測試
tests/nested/run.sh build      # 在隔離的 KWin 裡實際操作，不需要螢幕，約 25 秒
```

第二項需要 `bubblewrap`、`python-dbus`、`python-pillow`、`libkscreen` 與 `gcc`。它碰不到你的桌面。結果和截圖在 `.sandbox-nested`。

## 授權

程式全部自行撰寫，圖像皆為原創。參與開發時，請不要描繪或複製別人的圖。

Copyright 2026 Cat and Mouse contributors，以 [GPL-2.0-or-later](LICENSE) 授權。`tests/nested/protocol` 裡有兩個只給測試使用的檔案來自其他專案：
`fake-input.xml`（LGPL-2.1-or-later）與 `pointer-constraints-unstable-v1.xml`（MIT）。
