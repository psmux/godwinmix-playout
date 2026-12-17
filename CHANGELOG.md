# Changelog

## 1.2.0

* Each item's end time can be changed. Click the end time or the length on a row, press E on the selected row, or use Plays for in the item editor. An end earlier than the natural end cuts the item there and the next item starts; a later end plays the file again from its in point until that time, for short loops and promos. A length can be typed instead of an end time.
* Rows with their own end say trimmed or extended, and Reset gives the natural end back. Mistakes show under the row in plain words: an end has to be after the item's start and an item plays for at least a second. Times are in the computer's local time and an end past midnight is on the next day.
* Every item after an edited one moves. The list keeps the play length, not a clock time, so it is saved with the playlist, survives a restart, and stays with an item that is moved. A list without a schedule plays each item for its set length too.
* The output cuts an item on the frame its end time falls on, with no black frame or frozen picture, and opens the next pass of an extended item ahead of time so it follows with no gap. A new end time counts at once for the item on air. Only the file being played is decoded, as before.
* A scheduled item picked up after a restart or a jump is now on the clock's frame; it was one frame ahead.
* A video file's length is now counted to its last picture. It was the longest track, often the sound, and the output ends an item on its last picture, so in files whose sound runs on past the picture every later item started early by the difference (2.2 s in the test files).
* A scheduled list that played out a moment before the clock's end no longer opens its last item again for a second or two.

## 1.1.0

* An optional schedule for the list. Set the start time of the first item, once on a date, daily or on chosen weekdays. Each item starts when the one before ends, from its length, in and out points or picture time, so every file in the list gets a start and an end and the list plays through on the clock with no one at the desk.
* The list shows each item's start time, end time and duration. Adding, removing or reordering an item works the times out again at once.
* Before the start the output shows black, a holding picture or the last frame, as chosen; after the last item it stops, holds or loops.
* The output follows the wall clock: the first item opens five seconds early and goes on air on its start frame, and once a second the list is checked against the clock, so a restart, a stall or an edit picks up the right item at the right point. Times use the system time zone and its daylight saving rules.
* A list with no schedule plays as before. The schedule costs one check a second, not a timer per item, so a long list adds no load on a small machine.
* The state tool carries the schedule, and a new schedule tool reads one and checks a new one before it is saved.
* The preview and the now playing box no longer stay black, and list rows no longer keep the camera placeholder, for a file added while it was still being read. They ask for their picture again once the file has been probed.
* A thumbnail no longer blocks on a hardware decoder that has stopped taking data, which could end thumbnails and file checks for the rest of the session. A thumbnail the hardware decoder does not give in time is made once in software, and a failure is logged.
* The media library shows the thumbnails the list already made.

## 1.0.0

* A playlist of video, sound and picture files as one GodwinMix source, played
  back to back with no black frame, no gap in the sound and no jump in the
  timestamps, measured off the mixer's programme.
* Loop the list or one item, shuffle, cue, play now, skip, previous, pause,
  seek, in and out points, picture times and a hold on an item's last frame.
* Mixed sizes, frame rates and codecs come out at the show's canvas, fitted,
  filled or stretched.
* Video decoded by the platform's own decoders, and openh264, dav1d, libvpx
  and libde265; everything else in Rust. No FFmpeg.
* A panel in the mixer: now playing with time left in the item and the list,
  next up, thumbnails, drag to reorder, the media library, upload and drop,
  keyboard shortcuts, light and dark themes, phone layout.
* Tools for the CLI, MCP and agents: state, play, pause, next, previous,
  play_item, cue, seek and thumbnail.
