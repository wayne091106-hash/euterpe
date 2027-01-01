<div align="center">

<img src="docs/pictures/icon.png" width="96" alt="">

# Euterpe

**把一首歌聽成一片夜空的音樂播放器**

播放 YouTube Music 曲庫，也播你電腦裡的音樂檔。用 Rust、Tauri 和 Svelte 寫成，Windows 可以用，Android、macOS 和 Linux 是測試版。

[English](README.md) · 繁體中文

</div>

<img src="docs/pictures/field.webp" width="100%" alt="星野主題：歌曲播放時，星軌在露天銀幕上方轉動">

<p align="center"><sub>一首歌從頭到尾的縮時。最亮那顆星就是進度條，抓著它就能拖。其他星星是你聽過的歌，聽得越多，天空越滿。點一顆星，就能再聽一次那首歌。</sub></p>

## 七個聽歌的地方

每個主題都用自己的方式告訴你歌走到哪裡，預設會依歌曲自動挑一個。多數主題有深淺兩種版本。

<table>
<tr><td width="50%"><img src="docs/pictures/sail.webp" alt="候潮：歌越往後，水位越高"></td><td width="50%"><img src="docs/pictures/eclipse.webp" alt="蝕：葉縫間落下的月牙光"></td></tr>
<tr><td align="center"><sub>候潮：歌越往後，水位越高</sub></td><td align="center"><sub>蝕：葉縫間落下的月牙光</sub></td></tr>
<tr><td><img src="docs/pictures/rain.webp" alt="過雨：歌結束時雨也停了"></td><td><img src="docs/pictures/dome.webp" alt="穹：陽光慢慢走過牆面"></td></tr>
<tr><td align="center"><sub>過雨：歌結束時雨也停了</sub></td><td align="center"><sub>穹：陽光慢慢走過牆面</sub></td></tr>
<tr><td><img src="docs/pictures/roof.webp" alt="天窗：從上往下看，影子跟著時間轉"></td><td><img src="docs/pictures/plain.webp" alt="素：只想看封面的時候"></td></tr>
<tr><td align="center"><sub>天窗：從上往下看，影子跟著時間轉</sub></td><td align="center"><sub>素：只想看封面的時候</sub></td></tr>
</table>

## 它從你怎麼聽，學你喜歡什麼

聽完、跳過、重播、收藏都算數，全部在你自己的電腦上計算。每首推薦都會說明原因，不想再聽到的歌或歌手可以永久排除。播自己的歌單時，也能穿插一首你還沒收藏的歌，頻率由你決定，也可以關掉。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/pictures/home-light.webp">
  <img src="docs/pictures/home-dark.webp" width="100%" alt="首頁：正在播放和接下來的歌，排在一條時間線上">
</picture>

## 看得見的音樂

每首歌都留著封面的顏色，所以每張歌單長得都不一樣，一個月聽了什麼也看得出形狀。

<img src="docs/pictures/recap.webp" width="100%" alt="回顧頁：一個月的聆聽紀錄疊成顏色">

<table>
<tr><td width="50%"><img src="docs/pictures/library.webp" alt="音樂庫"></td><td width="50%"><img src="docs/pictures/playlists.webp" alt="播放清單"></td></tr>
<tr><td align="center"><sub>音樂庫</sub></td><td align="center"><sub>播放清單</sub></td></tr>
</table>

## 還有這些

- **收藏和最愛分開。** 按愛心就收進音樂庫，按星星標出真正喜歡的。可以分開播，也可以讓最愛的歌出現得更多。
- **自己的檔案也能播。** 加入資料夾、把檔案拖進視窗，或從別的程式直接開啟，支援 MP3、FLAC、WAV、AAC、ALAC、OGG、Opus 和 AIFF。收藏的歌如果你有檔案，就直接播檔案，不用連線。沒有封面的，程式會畫一張。手機上從有音樂的資料夾裡挑。
- **整包搬過來。** Google Takeout 的壓縮檔直接丟進來，CSV 或貼連結也行。壓縮檔裡的留言、搜尋和訂閱一律不讀。
- **這是什麼歌？** 認得出身邊或電腦正在播的歌。沒認出來的錄音會留著，之後再試。哼歌可以找你自己收藏的歌。
- **同步歌詞**，可以自己編輯，也能浮在桌面上，繁簡自動轉換。
- **有計畫的佇列。** 準時在 23:00 結束、由慢到快、照封面顏色排，或只播副歌。
- **朋友用手機點歌**，連同一個 Wi-Fi 就好，不用裝 App。
- **每台裝置同一個音樂庫**，存在你自己 Google 雲端硬碟的隱藏資料夾，中間沒有我們的伺服器。
- **自己會更新。** 電腦版會抓好新版，等沒在播歌的時候換上。手機版會通知你，直接在 App 裡安裝。
- **收起來就很安靜。** 縮到系統匣只用 36 到 49 MB 記憶體，不吃處理器。
- English、繁體中文、简体中文、日本語。

## 怎麼用

**[下載最新版](https://github.com/wayne091106-hash/euterpe/releases/latest)**

| | |
|---|---|
| Windows 10、11 | `x64-setup.exe`。每天都在用的版本。安裝檔沒有買付費憑證，Windows 可能會擋一次，按「其他資訊」再按「仍要執行」。 |
| Android 8 以上 | `arm64.apk`。已經在實體手機上使用，試過的機型還不多。 |
| Apple 晶片的 Mac | `aarch64.dmg`。測試版，在測試機上能編譯、能開啟，還沒有人實際用過。 |
| Linux | `.AppImage` 或 `.deb`。測試版，狀況和 Mac 相同。 |

下載版預設使用 YouTube 官方的內嵌播放器。等化器、變速、交疊淡入，以及 Android 關螢幕後繼續播，都需要直接播放，可以在設定裡切換。Windows 和 Android 的下載版有同步功能。

自己建置的版本預設就是直接播放。需要 Rust 1.96、Node 24 和 Bun，Windows 另外需要 WebView2。


    cd ui && bun install --frozen-lockfile && node_modules/.bin/vite build
    cd ../app && ../ui/node_modules/.bin/tauri build

建置、測試、播放方式和記憶體用量：[docs/development.md](docs/development.md)。發行與同步金鑰：[docs/release.md](docs/release.md)。這兩份是英文。

## 先說清楚

**隱私。** 播放紀錄、評分和歌詞都存在你自己的裝置上。開啟同步後，資料會放進你自己 Google 雲端硬碟的隱藏資料夾，只有這個程式能開。辨識歌曲時只會送出聲音特徵給 Shazam，不會送出錄音；查歌詞時會把歌名和歌手送到 LRCLIB。檢查新版時會讀取這個專案在 GitHub 上的一個檔案，可以在設定裡關掉。完整說明在[英文版](README.md#good-to-know)。

**獨立專案。** Euterpe 與 Google、YouTube、Shazam、LRCLIB 沒有關係，也沒有得到他們背書。這裡不存放任何音樂，使用時請自行遵守各服務的條款。直接播放不在 YouTube 服務條款允許的範圍內，也可以設定成只用 YouTube 官方的內嵌播放器。

**怎麼做出來的。** 一個人構想和把關，程式碼和 AI 助理 Claude 一起寫。

**圖片。** 用的是示範資料：古典樂曲名、另外畫的封面和虛構的播放紀錄。

**授權。** GNU 通用公共授權條款第 3 版，見 [LICENSE](LICENSE)。第三方來源列在[英文版](README.md#good-to-know)。
