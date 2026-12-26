# 貓與滑鼠 GNOME 版（Ubuntu）

給 GNOME 桌面 Wayland 工作階段使用的 GNOME Shell 擴充套件，也就是 Ubuntu 預設的桌面。貓咪的動作和畫圖與 KDE 版共用同一份核心（`core/`），在這裡編譯成 WebAssembly。

適用 GNOME 46 到 51。每次修改只在最新的 Ubuntu 26.10（GNOME 51）測試；46、49、50 在加入 51 之前測過，47、48 沒有執行過。
在登入畫面選了「Xorg」的工作階段不能用：GNOME 在那裡看不到視窗裡的點擊。

## 安裝

Ubuntu 可以改用 `.deb`，見[各平台的安裝說明](../docs/platforms.md#ubuntu預設的-gnome-桌面)。自己安裝擴充套件：

```sh
gnome/build.sh        # 需要 rustc（含 wasm32-unknown-unknown）、glib-compile-schemas、python3
gnome-extensions install --force build-gnome/catandmouse@djhih.github.io.shell-extension.zip
```

登出再登入，然後執行：

```sh
gnome-extensions enable catandmouse@djhih.github.io
gnome-extensions prefs catandmouse@djhih.github.io     # 設定
```

「擴充套件」程式（`gnome-shell-extension-prefs` 或 Extension Manager）也可以開關和設定。更新時重新安裝，再登出登入一次；登出前舊的貓咪會照常運作。

移除：`gnome-extensions uninstall catandmouse@djhih.github.io`

## 桌面不正常時

貓咪的程式出錯時會自己停用，一般游標立刻回來，直到下次登入前都不會再出現；「擴充套件」裡會寫出原因。
GNOME Shell 本身重新啟動時，游標一定會先恢復。要手動關掉，可以按 `Ctrl+Alt+F3` 登入文字主控台後執行：

```sh
gsettings set org.gnome.shell disable-user-extensions true
```

## 已知限制

- 沒有滑鼠硬體游標的環境（例如虛擬機器）裡，程式換游標時，一般游標可能閃現一格畫面。Xwayland 要等游標真的畫出來，才會送下一個形狀。
- 使用另一套游標主題的程式（不是你選的，也不是 Adwaita），箭頭會照原樣顯示在貓咪旁邊。
- 程式把游標鎖在原地時，貓咪會讓開；只限制在一個範圍內時不會，因為 GNOME 沒有提供這項資訊。
- 整個螢幕的截圖和錄影會拍到貓咪。
- 「用按鍵切換」只在這次登入有效。
- GNOME 50 以前搭配舊的 NVIDIA 驅動程式時，如果睡眠後不必解鎖螢幕，貓咪或圓點的圖案可能會壞掉。鎖定再解鎖一次就會重畫。

## 測試

```sh
docker build -t catandmouse-gnome gnome/tests        # Ubuntu 26.10
docker build -t catandmouse-package dist
gnome/tests/run.sh build-gnome        # 在容器裡的 GNOME Shell 實際操作，約 40 秒；只測一組時在後面加上名稱，例如 pointer
```

結果和截圖在 `build-gnome/test`。
