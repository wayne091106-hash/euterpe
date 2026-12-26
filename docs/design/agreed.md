# Agreed, round 5

The design rules every screen follows.

## The idea
The app is one line of clock time, drawn as a trail. A solid line is what has been, a point is what is now or chosen, dots are what is still to come. The same three marks carry the seek line, the time axis on home, the queue, choices, switches and the ways to import.

## The horizon
- The foot of every page is the ground: 112 high, its upper edge a parabola 30 deep. That edge is the seek line.
- Content runs on beneath it and is cut by the curve, never by a straight edge. What scrolls gets `--lap` below its last row, what stands still keeps clear by the same amount.
- Elapsed and total time stand beside the artist, not on the line.
- The plain player has the same horizon, lifted by 16.

## Marks and controls
- No cards, no filled pills, no plates behind groups. Distance and alignment do the grouping.
- One main action on a page: a ring of 52 with an icon, its word beside it. Every other action is a word on a hairline.
- Choices are words; the point travels to the one that is chosen.
- Only the playing song's point glows.
- Pictures have corners of 2 to 3.

## Glass
Only for what floats: menus, notices, dialogs, tips. Frosted, never bent: one wide blur, the light behind it evened out, a faint tint and a one-point edge of the same strength all round. The same everywhere, and text keeps 4.5:1 over any cover. See `.glass` in `ui/src/app.css`.

## Type
- Display sizes are thin: 250 dark, 300 light. Below 34 use 330 and 380. Weight 200 only from about 90 up.
- Rows are 450, the playing row 650. A title that is playing is never the lightest thing in a list.

## Skeleton
- Edges 40. Side column `clamp(256px, 22.5vw, 380px)`, gutter 32. Top line 64, on the search page 112 with the field as its headline.
- One large picture per page at most, except where pictures are the data. On home it is the playing song.
- Phone: the main action stands above the docked video.

## Worlds (player themes)
Six drawn places and one plain page. Each place has one thing that moves with the song, and that thing is the seek bar.
星野 a drive-in screen under turning stars; 候潮 a boat whose sail is the picture, with the tide; 蝕 a wall with leaf shadows during an eclipse; 過雨 a bus stop with a passing storm; 穹 a round hall with the patch of light from its opening; 天窗 a roof from above with the edge of a shadow; 簡潔 type and the horizon only.
By default the place is chosen from the cover's colours, the tempo and how the loudness develops (`ui/src/lib/cast.js`).
A new place has to hold up next to 星野, in light and dark, with square and wide pictures, and upright on a phone.

## Truth
- Bars only from decoded audio. Otherwise a plain line with a tick for each timed lyric.
- Reasons come from the play log or the graph of related songs, never invented.
- Dates of imported likes are not shown.

## Official player
Its seat is the large picture on home and the picture in the player. On other pages it sits at the foot of the left column, at least 200 high, and nothing covers it. On a phone it leaves the page while the song is paused.

## Words
播 means play, 放 only means put. No sentence that explains the interface.
