# 各平台的狀態、安裝與救回

貓咪的動作和畫圖都來自同一份核心（`core/`），每種桌面各有一層自己的程式。

| 你的桌面 | 用哪個版本 | 狀態 |
|---|---|---|
| Ubuntu 26.10 預設的桌面（GNOME，Wayland） | GNOME Shell 擴充套件：`gnome-shell-extension-catandmouse_1.1.0_all.deb` | 已在容器裡測過 |
| Ubuntu 26.10 上使用 X11 的桌面，例如 Xfce、MATE、Cinnamon、i3 | X11 程式：`catandmouse_1.1.0_amd64.deb` | 已在容器裡測過 |
| KDE Plasma 6.7、6.8（Wayland） | KWin 效果 | 見 [README](../README.zh-TW.md) |
| Windows 10、11 | 安裝程式 `CatAndMouse-1.1.0-windows-x64-setup.exe`，或免安裝的 `.zip` | 已在 GitHub 的測試機上測過 |
| macOS 15、26、27 | `CatAndMouse-1.1.0-macos.zip` | 已在 GitHub 的測試機上測過；13、14 沒有測過 |

不確定是 Wayland 還是 X11 時，在終端機執行 `echo $XDG_SESSION_TYPE`。

除了 KDE 版，都可以從[最新的發行版](https://github.com/djhih/cat-and-mouse/releases/latest)下載。KDE 版必須配合你電腦上的 KWin 版本，所以要自己建置，見 [README](../README.zh-TW.md#安裝)。

想自己建置其他版本時，Linux 上只需要 Docker；macOS 版只能在 Mac 上建置，見 [macOS 版說明](../desktop/macos/README.md#自己建置)：

```sh
dist/build.sh              # Ubuntu；成品與 SHA256SUMS 在 dist/out
dist/build.sh windows      # Windows
```

## Ubuntu 版怎麼檢查的

只測最新的 Ubuntu 26.10，更早的版本沒有再測。所有測試都在容器裡進行，還沒有在實體電腦上用過。

- **GNOME**：在沒有螢幕的 GNOME Shell 51 裡用模擬的滑鼠操作，共 111 項。真正的顯示卡、登入畫面、睡眠後喚醒都沒有試過。
- **X11**：在虛擬的 X 伺服器上測 38 組，包含 openbox、i3、xfwm4、marco 和 Cinnamon 6.6，有些另外測了開與不開合成器的情況。
- **套件**：在全新的容器裡只安裝必要的相依套件，執行後再移除，確認沒有留下檔案。

兩個版本都有全部的功能：各種反應（包含調整音量時冒出 MEOW 對話框）、保留文字和連結等特殊形狀，以及在全螢幕、螢幕鎖定、
遊戲鎖住游標時讓開。

## Windows 和 macOS 版怎麼檢查的

在 GitHub 的測試機上，用模擬的滑鼠實際操作：移動、點擊、捲動、拖曳、甩動、文字與連結的游標、全螢幕、選單、設定頁、登入時自動啟動的開關，
並在正常結束、強制結束和移除之後，確認一般游標回來了。

- **Windows**：Windows 11、Windows Server 2022（桌面和 Windows 10 相同）與 2025，各八十多項；包含 100% 到 175% 的縮放、更換解析度、
  鎖定螢幕，以及安裝、更新和移除。測試用的 Windows 11 是 ARM 版，以內建的模擬執行這個 x64 程式。發行版的檔案用 Microsoft 的編譯器，
  `dist/build.sh windows` 做出來的用 MinGW；後者只在 Server 2025 上測。
- **macOS**：15 與 26（各測 Apple 晶片和 Intel），以及 27（Apple 晶片），每個系統約六十項；包含真的「文字編輯」程式、Dock、系統的密碼對話框、
  螢幕截圖工具和關閉螢幕。macOS 26 的 Intel 測試機太慢，沒有測到「文字編輯」和系統的對話框；兩台 Intel 都沒有真的關掉螢幕。

**還沒有試過的**：有人在自己的電腦上長時間使用、多個螢幕、Retina 螢幕、觸控板、筆和觸控螢幕、真的遊戲、睡眠後喚醒、切換使用者，以及登出再登入後的自動啟動。

每次更新 `main`，GitHub 都會照 `.github/workflows/build.yml` 重新建置所有版本並重跑上面這些測試，包括 Ubuntu 的。
KDE 版在當天的 Arch Linux 上建置並跑單元測試；需要顯示卡的 `tests/nested` 不在裡面。

## 安裝與移除

### Ubuntu，預設的 GNOME 桌面

```sh
sudo apt install ./gnome-shell-extension-catandmouse_1.1.0_all.deb
```

登出再登入，然後啟用：

```sh
gnome-extensions enable catandmouse@djhih.github.io
gnome-extensions prefs catandmouse@djhih.github.io       # 設定
```

也可以用「擴充套件」程式開關和設定。更新後同樣要重新登入。移除：

```sh
gnome-extensions disable catandmouse@djhih.github.io
sudo apt remove gnome-shell-extension-catandmouse
```

不想用 `sudo` 的話，改用 `gnome-shell-extension-catandmouse-1.1.0.zip`（自己建置時是 `dist/out` 裡的 `.shell-extension.zip`），見 [GNOME 版說明](../gnome/README.md)。

### Ubuntu，使用 X11 的桌面

```sh
sudo apt install ./catandmouse_1.1.0_amd64.deb
```

從程式選單打開「貓與滑鼠」。面板上有圖示可以設定和結束；沒有圖示的面板，請對程式選單裡的項目按右鍵，
或執行 `catandmouse --settings`、`--toggle`（暫停或繼續）、`--quit`。在 Wayland 裡啟動時它會說明原因並結束。

```sh
sudo apt remove catandmouse                          # 會先結束貓咪
rm -rf ~/.config/catandmouse ~/.config/autostart/catandmouse.desktop      # 個人設定
```

### KDE

見 [README 的「安裝」](../README.zh-TW.md#安裝)。

### Windows

執行安裝程式，或把 `.zip` 解壓縮後執行 `catandmouse.exe`。兩種都不需要管理員權限，只裝給目前的使用者。

程式沒有數位簽章。第一次打開下載的檔案時，Windows 會顯示「Windows 已保護您的電腦」：按「其他資訊」，再按「仍要執行」。
如果 Windows 11 開著「智慧型應用程式控制」，就沒有這個選項，也就不能使用。

貓咪在時鐘旁的圖示裡，通常收在小箭頭後面；按右鍵可以設定、暫停、設定登入時自動啟動和結束。再執行一次程式會打開設定頁。

移除：「設定」>「應用程式」>「已安裝的應用程式」。移除時會問要不要連個人設定一起刪除。

### macOS

見 [macOS 版說明](../desktop/macos/README.md)。

### 檔案的來源

這些檔案沒有數位簽章，`apt` 也不會替你檢查單獨下載的 `.deb`。安裝時會以系統管理員身分執行套件裡的指令，所以來源不明的請不要安裝，
最保險的是自己建置。從別處拿到檔案時，先和[發行版](https://github.com/djhih/cat-and-mouse/releases)裡的 `SHA256SUMS` 比對：Linux 用 `sha256sum 檔案`，
macOS 用 `shasum -a 256 檔案`，Windows 在 PowerShell 用 `Get-FileHash 檔案`。

## 游標不見了怎麼辦

先動一下滑鼠，等兩秒。貓咪結束時，一般游標會自動回來。還是沒有的話：

| 桌面 | 只用鍵盤 |
|---|---|
| GNOME | 按 Ctrl+Alt+F3，登入後執行 `gsettings set org.gnome.shell disable-user-extensions true`，再按 Ctrl+Alt+F1 或 F2 回到桌面 |
| X11 | 按 Ctrl+Alt+F3，登入後執行 `pkill catandmouse`，再按 Ctrl+Alt+F1、F2 或 F7 回到桌面 |
| KDE | 見 [README 的「桌面不正常時」](../README.zh-TW.md#桌面不正常時) |
| Windows | 按 Windows+R，輸入 `"%LOCALAPPDATA%\Programs\CatAndMouse\catandmouse.exe" --quit` 再按 Enter；免安裝版請換成你放的位置 |
| macOS | 按 Command+空白鍵，輸入「終端機」並按 Return，再執行 `killall catandmouse` |

都沒有用時，請登出再登入。貓咪從不把隱藏的游標存進系統設定，所以重新登入後就會是原本的樣子。
如果設定了登入時自動啟動，貓咪也會跟著回來。

為什麼它應該會自己回來：

- **GNOME**：出錯時擴充套件會自己停用並顯示游標；GNOME Shell 重新啟動後，游標本來就是看得見的。
- **X11**：隱藏跟著程式走，程式一結束，系統就會取消。程式自己卡在運算裡時，大約十秒內會被系統結束。
- **Windows**：這裡不能隱藏游標，只能換成透明的，而那會留到程式結束之後。所以另有一個守衛程式，貓咪一結束就把游標換回來；守衛被結束時，
  貓咪也會換回來，再啟動新的守衛。只有兩個同時被強制結束，才要用上面的指令或登出。
- **macOS**：隱藏跟著程式走。程式卡住超過五秒，也會被系統結束。

## 已知限制

所有版本：整個螢幕的截圖和錄影會拍到貓咪。

- **GNOME**
  - 不支援 Xorg 工作階段。GNOME 52 以後的版本要先確認過才會開放。
  - 出錯停用後，要重新登入才會再出現。
  - 其他的見 [GNOME 版說明](../gnome/README.md#已知限制)。
- **X11**
  - Cinnamon 自己的選單開著時，會換回一般游標。
  - 遊戲鎖住游標但沒有隱藏它時，認不出來。
  - 圖示需要支援 StatusNotifierItem 的面板。
  - 沒有 `pactl`（套件 `pulseaudio-utils`）時，貓咪不會對音量有反應。
- **KDE**：見 [README](../README.zh-TW.md#已知限制)。
- **Windows**
  - 開始功能表、通知和工作檢視永遠在所有程式之上，貓咪在那裡會換回一般游標。
  - 用遠端桌面連線時，貓咪會休息。
  - 其他程式換掉系統游標時，箭頭最多有一秒會出現在貓咪旁邊。
- **macOS**：見 [macOS 版說明](../desktop/macos/README.md#已知限制)。

## 還沒完成的事

- 在實體的 Ubuntu、Windows 和 Mac 上使用，確認游標會消失也會回來，包含強制結束、鎖定、睡眠和登出。
- Windows 上用筆記型電腦的觸控板以兩指捲動時，在許多程式裡貓咪不會打滾，因為系統不把它當成滾輪告訴其他程式。
- X11 程式裡的 `gethostname` 函式庫只以 Apache-2.0 授權，和 GPL 第 2 版不相容，和第 3 版相容。所以原始碼仍是 GPL-2.0-or-later，
  但編譯好的 X11 程式以 GPL-3.0-or-later 散布，套件的 `copyright` 已經寫明。

## 重跑測試

```sh
cargo test --workspace                             # 核心與桌面程式的邏輯
dist/build.sh                                      # 後四項測試的是這裡做出來的成品
dist/test/debs.sh                                  # 在全新的 Ubuntu 容器裡安裝、執行、移除（需要網路）
# 設定頁；需要 bubblewrap、Node 22 以上和 Chrome，GitHub 上的流程沒有這一項
desktop/src/settings/test/run.sh build-dist/deb/catandmouse/usr/bin/catandmouse

docker build -t catandmouse-x11 desktop/linux/test   # 這兩個映像檔只要建置一次
docker build -t catandmouse-gnome gnome/tests
OUT=$PWD/build-dist/x11 desktop/linux/test/run.sh build-dist/deb/catandmouse/usr/bin/catandmouse
gnome/tests/run.sh build-dist/gnome
```
