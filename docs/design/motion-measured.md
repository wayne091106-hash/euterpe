# Motion measured from the three reference videos

All three are true 60 fps. Every number below was read from the original frames.

## Film
| What | Measured | Used in Euterpe |
|---|---|---|
| Run of the light edge | 1.71 s, cubic-bezier(.29, .14, .46, 1), fit error 0.15 % of the width | Critically damped spring for long seeks, opening and new songs, so it can be interrupted at speed |
| Peak speed | 0.98 card widths per second, reached at 37 % of the way | Edge bends more while it moves fast |
| Change of colours | 170 to 220 ms, title fades out first, new title follows | 210 ms, then text fades in over 220 ms |
| Folds behind the edge | Seven, at 2.7, 4.6, 7.2, 10.6, 14.5, 19.3 and 24.7 % of the width. The distances stay fixed: the folds travel as one train | Nine at similar distances. A new lyric line sends one fold out of the edge and moves the others back one place, 55 ms apart |
| Shape of the edge | Up to 1.3 % either side of its mean, almost straight as it stops | Same, pinned flat at both ends of the song |
| Between two folds | Light just behind a fold, darkening towards the next, one thin bright line | Same profile |

## Pixel
- The handle and the scene follow the pointer about four frames (65 ms) late. Euterpe's light follows the hand with a 55 ms time constant.
- A change of palette grows across the picture as an ordered dot pattern in about 8 frames.
- Digits roll and dissolve into dots at the top and bottom of their window.

## Liquid
- Constant slow flow with no settling. It carries no information.

## What this changed
Folds were first drawn at the place in the song where a line had ended and stayed there. In the reference they never stand still. A still fold also makes a four-minute song look frozen, because the edge itself moves only about 5 px per second. Moving the train once per sung line gives motion at the pace of the song.
