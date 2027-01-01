"""Writes the two public pages in public/. Run again after changing the words below."""
import math, random, pathlib
HERE = pathlib.Path(__file__).parent / 'public'; CONTACT = 'contact@omnicore-lab.dev'; DAY = '2026-12-27'
random.seed(7)
def arcs():
    out = []
    for i in range(46):
        r = 60 + i * 21 + random.random() * 9
        for _ in range(2 + i // 9):
            a, d = random.random() * math.tau, .16 + random.random() * .5
            x, y, u, v = 860 + r * math.cos(a), 250 + r * math.sin(a), 860 + r * math.cos(a + d), 250 + r * math.sin(a + d)
            out.append(f'<path d="M{x:.0f} {y:.0f}A{r:.0f} {r:.0f} 0 0 1 {u:.0f} {v:.0f}" stroke="{random.choice(["#fff", "#cfd8ff", "#f4d3e6", "#ffe4bd"])}" opacity="{.12 + random.random() * .5:.2f}" stroke-width="{random.choice([1, 1, 1.5, 2])}"/>')
    return ''.join(out)
CSS = '''
:root{color-scheme:dark;--ink:#f1f0f7;--dim:#b4b5cc;--lamp:#ffd9a8}
*{box-sizing:border-box}
body{margin:0;background:#0b0f26;color:var(--ink);font:400 17px/1.85 "Noto Sans TC","PingFang TC","Microsoft JhengHei UI",system-ui,sans-serif;-webkit-font-smoothing:antialiased}
a{color:var(--lamp);text-underline-offset:5px;text-decoration-thickness:1px}a:focus-visible{outline:2px solid var(--lamp);outline-offset:4px}
header{position:relative;overflow:hidden;background:linear-gradient(#0b1030,#1c2355 58%,#5a4f86 88%,#8d7597)}
header>svg{position:absolute;inset:0;width:100%;height:100%}
header>svg.land{inset:auto 0 0;height:clamp(20px,4.6vw,60px)}
header>div,main,footer{position:relative;width:min(100% - 48px,920px);margin-inline:auto}
header.tall>div{min-height:min(82vh,700px);display:flex;flex-direction:column;justify-content:flex-end;padding-block:120px 84px}
header.low>div{padding-block:72px 92px}
h1{margin:0;font-weight:200;font-size:clamp(54px,11vw,118px);line-height:1.04;letter-spacing:-.02em}
header.low h1{font-size:clamp(38px,6vw,62px);letter-spacing:0}
header p{margin:18px 0 0;max-width:36em;font-size:clamp(18px,2.2vw,22px);line-height:1.65;text-wrap:balance}
.back{display:inline-block;margin-bottom:26px;color:var(--ink)}
main{padding-block:72px 40px}
section{display:grid;grid-template-columns:minmax(0,230px) minmax(0,1fr);gap:10px 48px;padding-block:30px}
h2{margin:0;font-weight:400;font-size:23px;line-height:1.5}
section p,section ul{margin:0 0 14px;max-width:36em}section ul{padding-left:1.2em}
.en{border-top:1px solid #ffffff24;margin-top:44px;padding-top:28px}
footer{padding-block:28px 72px;color:var(--dim);font-size:15px}footer p{margin:0 0 8px}
@media(max-width:680px){section{grid-template-columns:minmax(0,1fr)}main{padding-block:44px 24px}}
'''
def page(name, title, about, kind, head, zh, en, foot):
    sec = lambda l: ''.join(f'<section><h2>{h}</h2><div>{b}</div></section>' for h, b in l)
    (HERE / name).write_text(f'''<!doctype html>
<html lang="zh-Hant"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><meta name="description" content="{about}"><link rel="icon" href="icon.svg"><style>{CSS}</style></head>
<body><header class="{kind}"><svg viewBox="0 0 1280 760" preserveAspectRatio="xMidYMid slice" fill="none" stroke-linecap="round" aria-hidden="true">{arcs()}</svg><svg class="land" viewBox="0 0 1280 60" preserveAspectRatio="none" aria-hidden="true"><path d="M0 61V34Q640 -22 1280 34V61Z" fill="#0b0f26"/></svg><div>{head}</div></header>
<main>{sec(zh)}<div class="en" lang="en" id="en">{sec(en)}</div></main><footer>{foot}</footer></body></html>
''', encoding='utf-8', newline='\n')
mail = f'<!--email_off--><a href="mailto:{CONTACT}">{CONTACT}</a><!--/email_off-->'; policy = 'https://developers.google.com/terms/api-services-user-data-policy'
page('index.html', 'Euterpe 音樂播放器', 'Euterpe 是 Windows 和 Android 上的音樂播放器，播放 YouTube Music 曲庫的歌，並透過你自己的 Google 雲端硬碟在裝置間同步。', 'tall',
 '<h1>Euterpe</h1><p>Windows 和 Android 上的音樂播放器，播放 YouTube Music 曲庫裡的歌。</p>',
 [('聽歌', '<p>搜尋歌名、歌手或一句歌詞，直接播放。有同步歌詞、等化器、睡眠定時，還有七種跟著歌變化的播放畫面。</p>'),
  ('推薦', '<p>看你聽完哪些、跳過哪些，在你的裝置上算出下一首。每首推薦都會說明原因，不喜歡的歌和歌手可以不再出現。</p>'),
  ('換裝置接著聽', '<p>登入 Google 後，收藏、歌單、播放紀錄和聽到一半的歌會在你的手機和電腦之間同步。</p>'),
  ('為什麼要 Google 權限', '<p>同步的資料放在你自己的 Google 雲端硬碟，一個只給 Euterpe 用的隱藏資料夾。Euterpe 看不到你雲端硬碟裡的其他檔案。不開同步就不需要這個權限。</p><p><a href="privacy">隱私權政策</a></p>')],
 [('Euterpe', '<p>A music player for Windows and Android that plays songs from the YouTube Music catalogue, with synchronised lyrics, an equaliser, a sleep timer and recommendations worked out on your own device.</p>'),
  ('Why it asks for Google Drive', '<p>If you turn on syncing, your saved songs, playlists, listening history and current queue are kept in a hidden folder of your own Google Drive that is set aside for Euterpe. It cannot see any other file in your Drive. Without syncing, no Google permission is needed.</p><p><a href="privacy#en">Privacy policy</a></p>')],
 f'<p>Euterpe 是獨立製作的軟體，與 Google 和 YouTube 沒有合作關係。</p><p lang="en">Euterpe is made independently and is not affiliated with Google or YouTube.</p><p><a href="privacy">隱私權政策 Privacy policy</a>　{mail}</p>')
page('privacy.html', 'Euterpe 隱私權政策', 'Euterpe 會存哪些資料、存在哪裡，以及怎麼刪除。', 'low',
 f'<a class="back" href="./">Euterpe</a><h1>隱私權政策</h1><p>更新日期 {DAY}　<a href="#en">English</a></p>',
 [('存在你的裝置上', '<p>播放紀錄、收藏、歌單、設定和一份簡短的錯誤紀錄，都存在你的裝置裡。Euterpe 沒有自己的伺服器，沒有廣告，也沒有使用分析。</p>'),
  ('Google 雲端硬碟', '<p>只有你開啟同步並同意之後，Euterpe 才會使用 Google 雲端硬碟。它只要求 <code>drive.appdata</code> 這一項權限，也就是讀寫自己的隱藏資料夾，看不到你的其他檔案。</p><p>那個資料夾裡有：收藏、歌單、播放紀錄、待聽的歌、不想再聽到的歌和歌手、你在兩首歌之間的選擇、自己改過的歌詞和起訖點、幾項口味設定、目前的播放清單和聽到的位置，以及裝置名稱。</p><p>這些資料只用來讓你的裝置保持一致。Euterpe 的開發者拿不到，也不會賣給或分享給任何人，不會用於廣告或訓練 AI 模型。</p>'),
  ('刪除同步的資料', f'<p>到「設定 → 帳號與資料」選「停止，並刪除雲端的資料」，隱藏資料夾裡的檔案就會刪掉，裝置上的資料會留著。</p><p>你也可以在 <a href="https://myaccount.google.com/connections">Google 帳戶的第三方連結</a>裡收回權限。</p>'),
  ('YouTube Music 帳號', '<p>要不要登入由你決定。登入在 Google 自己的頁面進行，Euterpe 看不到你的密碼。登入後會讀取你喜歡的歌和歌單，也可以在設定裡選擇把愛心傳回 YouTube Music。登入狀態只存在你的裝置，登出就會刪除。</p>'),
  ('會連到哪些服務', '<ul><li>YouTube 和 YouTube Music：搜尋、播放和封面。</li><li>LRCLIB：查歌詞時會送出歌名和歌手。</li><li>Shazam：使用聽歌辨識時，會送出由聲音算出的特徵，錄音本身不會送出。</li><li>GitHub：檢查有沒有新版本時，會讀取一個公開檔案。可以在設定裡關掉。</li></ul><p>這些服務會依各自的隱私權政策處理收到的資料。</p>'),
  ('Google API 使用聲明', f'<p>Euterpe 使用和轉移從 Google API 取得的資訊時，遵守 <a href="{policy}">Google API 服務使用者資料政策</a>，包括其中的「限制使用」規定。</p>'),
  ('聯絡', f'<p>有問題請寫信到 {mail}。政策有變動時，會更新這一頁和上面的日期。</p>')],
 [('On your device', '<p>Listening history, saved songs, playlists, settings and a short log of errors are stored on your device. Euterpe has no servers of its own, no advertising and no analytics.</p>'),
  ('Google Drive', '<p>Euterpe uses Google Drive only after you turn on syncing and agree. It asks for one permission, <code>drive.appdata</code>, which lets it read and write its own hidden folder. It cannot see your other files.</p><p>That folder holds your saved songs, playlists, listening history, songs put aside for later, songs and singers you ruled out, your choices between two songs, lyrics and start and end marks you edited, a few taste settings, the current queue and position, and the names of your devices.</p><p>The data is used only to keep your devices the same. The developer cannot access it. It is not sold or shared with anyone, and it is not used for advertising or for training AI models.</p>'),
  ('Deleting synced data', '<p>In Settings, under the account section, choose to stop and delete the data in the cloud. The files in the hidden folder are deleted and your devices keep theirs. You can also withdraw the permission under <a href="https://myaccount.google.com/connections">third-party connections</a> of your Google Account.</p>'),
  ('YouTube Music account', '<p>Signing in is optional and happens on Google&#39;s own page. Euterpe never sees your password. Once signed in, it reads your liked songs and playlists, and a setting lets it send your likes back to YouTube Music. The session is kept on your device only and is deleted when you sign out.</p>'),
  ('Services it contacts', '<ul><li>YouTube and YouTube Music, for search, playback and covers.</li><li>LRCLIB, which receives the song name and artist when lyrics are looked up.</li><li>Shazam, which receives a fingerprint computed from the sound when you use the recogniser. The recording itself is not sent.</li><li>GitHub, where the app reads one public file to see whether there is a new version. A setting turns this off.</li></ul><p>These services handle what they receive under their own privacy policies.</p>'),
  ('Google API disclosure', f'<p>Euterpe&#39;s use and transfer of information received from Google APIs adheres to the <a href="{policy}">Google API Services User Data Policy</a>, including the Limited Use requirements.</p>'),
  ('Contact', f'<p>Write to {mail}. Changes to this policy appear on this page with a new date.</p>')],
 '<p><a href="./">Euterpe</a></p>')
