# What the page with the questions says

When lazymkv is not sure about a disc, it asks you. This page has the texts that the app itself puts around those
questions, so that you can read them all once. The first column is the text, letter for letter. The second one says
where or when it shows.

What a question asks and why, what each answer does and what is still missing is on
[a page of its own](review-words.md). A few texts are the same as on the status page and are listed
[there](app-status-words.md): the buttons "Delete this copy" and "Try again", "One moment" while the app waits, and
most of the question before a copy is deleted.

A word in braces, such as `{title}`, stands for something that changes. The titles in the examples are made up.

## Around the question

### The list at the left

| Text | When |
|---|---|
| Back to the status | above the list; leads back to the status page |
| The questions | the name of the list, for a screen reader |
| Which movie? | which movie or show the disc is |
| Which folder? | which folder of your library it goes in |
| Which version? | what each video of the disc is |
| The whole movie? | the disc is much shorter than the movie |
| Sound | which sound tracks are kept |
| Subtitles | which subtitles are kept |
| A file in the way | your library has a file with this name already |
| A damaged copy | parts of the disc could not be read, or the copy failed its check |
| Sound, {video} | the disc has several videos: "Sound, video 2" |
| Subtitles, {video} | the same: "Subtitles, video 2" |
| A file in the way, {video} | the same: "A file in the way, video 2" |
| Look it over | the end of the list, and the title of the last page |

### Under each question in the list

| Text | When |
|---|---|
| Answered | the question has its answer; you can open it again |
| Now | the question that is open |
| Next | the question has no answer yet |
| Then lazymkv goes on | under "Look it over" |

### The sign and the answer

| Text | When |
|---|---|
| {title} · question {number} of {all} | the small line of the sign: "Seven Quiet Kettles · question 2 of 3". While nobody knows the movie, the disc's own name stands there, as on the status page: "The disc "PAPER LIGHTHOUSE"" |
| {title} · {video} · question {number} of {all} | the same for a question about one of several videos: its sound, its subtitles or a file in its way: "Seven Quiet Kettles · video 2 · question 4 of 8" |
| Question {number} of {all}. {question} | a screen reader reads this of the sign |
| Question {number} of {all}, {video}. {question} | the same for a question about one of several videos |
| lazymkv's guess | beside the answer that lazymkv proposes. It stays there when you choose another one |
| Your answer: {answer} | above the buttons, with one of the sentences below |
| Your answer: nothing is chosen yet. | lazymkv has no guess, or the answer may do harm and has to be yours |

### The buttons

| Text | When |
|---|---|
| Next | goes on. What you did not touch is answered with lazymkv's guess |
| Back | goes to the question before |
| Answer later | leaves the page. Your answers stay while the app runs, also with its window closed |

### When something changes

| Text | When |
|---|---|
| Something changed on this disc. 1 question is new. | lazymkv knows more now, or somebody changed something |
| Something changed on this disc. {number} questions are new. | the same, with several new questions |
| Something changed on this disc. Your answers still fit. | the same, and nothing is new |
| One more question about {title}. | you answered this disc, and lazymkv asks about it once more: "One more question about Seven Quiet Kettles." |
| lazymkv is busy at the moment. | the app asked for too much in a short time; "Try again" stands beside it above a question, and not beside a search, which has its own button |
| Your answers are kept. | lazymkv does not run or can't be reached; before it stands what the status page says about that |
| This disc has a question that this app does not know. Restart lazymkv. | lazymkv was updated, and this window is still the old one |

## Which movie or show is this?

| Text | When |
|---|---|
| Look it up | beside each movie or show; opens its page on themoviedb.org in your browser |
| Look it up: {title}, {year}, in your browser | a screen reader says this for that button |
| Look it up: {title}, in your browser | the same, for one without a year |
| You said that it is another movie. Search for it by name. | above the list, after "It is another movie." |
| Not in the list? Search by name | above the search |
| Search by name | in its place, when there is nothing to pick from |
| Search for the movie or show. | in place of "Pick a movie or show from the list, or search for it.", when there is nothing to pick from; it stands at the search then |
| A name, or an address on themoviedb.org | what can be typed into the search |
| Search | the button of the search |
| TMDb found nothing for "{text}". | nothing has that name; the list stays as it was |
| This is not the address of a movie or a show on themoviedb.org. | you typed another address |
| lazymkv takes names from TMDb. If it is not there, answer later. Anyone can add it on themoviedb.org. | under the search |
| What was copied | the disc was copied as a show and is a movie, or the other way round: a screen reader says this before the two answers about the copy |

After "Your answer:" stands one of these:

| Text | When |
|---|---|
| this is the movie {title} from {year}. | a movie is chosen |
| this is the movie {title}. | the same, for one without a year |
| this is the movie with this address. | you typed the address of a movie, and lazymkv did not look at it yet |
| this is the show {title} from {year}. | a show is chosen |
| this is the show {title}. | the same, for one without a year |
| this is the show with this address. | you typed the address of a show, and lazymkv did not look at it yet |
| go on with what was copied. | the disc was copied as the other kind, and you keep the copy |
| this copy is deleted. | the same, and you do not keep it |

A second sentence begins with a capital letter: "Your answer: this is the movie Seven Quiet Kettles from 1994. Go on
with what was copied."

## Which folder should it go in?

| Text | When |
|---|---|
| lazymkv remembers this for the movie. | under the folders |
| it goes in "{folder}". | after "Your answer:", for a folder that is there |
| it goes in a new folder. | the same, for a new one |
| lazymkv looks for the folder again. | the same, after "Look again." |

## Which version do you want?

### A video

| Text | When |
|---|---|
| {video}, {length} | above each video: "Video 1, 2 h 12 min" |
| {number} chapters. | how many chapters it has |
| 1 chapter. | it has only one |
| It fits the movie's length. | the video is as long as TMDb says, or nearly |
| It is {length} longer than the movie. | "It is 14 min longer than the movie." |
| It is {length} shorter than the movie. | "It is 14 min shorter than the movie." |
| This video is not in the copy. | the whole disc was copied, and this video is not there; it has no answers |
| lazymkv did not take this video from the copy. | the whole disc was copied, and this video was not taken from the copy; it has no answers |
| Name of this version | the field after "This is another version of it, called" |
| Extended Cut | a usual name that you can pick |
| Director's Cut | the same |
| Theatrical Cut | the same, but not while another video is chosen as the movie: that one is the movie as it came out first |

### Your answer

The parts stand one after the other: "Your answer: video 1 is the movie, video 2 is the Extended Cut, video 3 is left
out."

| Text | When |
|---|---|
| {video} is the movie | this one is the movie |
| {video} is the {name} | another version, with its name |
| {video} is another version | another version that has no name yet |
| {video} is an extra | it goes beside the movie |
| {video} is left out | it does not go to your library |
| {number} videos are extras | in place of the line for each, for more than three |
| {number} videos are left out | the same |
| this is the whole movie. | the disc is much shorter than the movie, and you use it as it is |
| it is another movie. | the same, and it is not that movie |

## Which sound track is the movie's? Which subtitles are the movie's?

### A track

| Text | When |
|---|---|
| {which} track | above each track, with a capital letter: "Second track". The next ten words can stand in it |
| first | "First track" |
| second | "Second track" |
| third | "Third track" |
| fourth | "Fourth track" |
| fifth | "Fifth track" |
| sixth | "Sixth track" |
| seventh | "Seventh track" |
| eighth | "Eighth track" |
| ninth | "Ninth track" |
| tenth | "Tenth track" |
| track {number} | the same from the eleventh on: "Track 11" |
| {track}, {language} | a screen reader says this for a track: "Second track, English". When lazymkv does not know the language, it says "Second track" alone |
| lazymkv could not read these subtitles. | in place of the lines, when lazymkv tried to read them and could not |

### Around the tracks

| Text | When |
|---|---|
| These lines are from the same moments of the movie, where a track has lines there. | above the tracks, when at least two of the tracks that it asks about show lines, so that you can compare them |
| It is left out too, since it is a simpler copy of a track that you left out. To keep it, choose "Keep it." | at a sound track that is a simpler copy of another one, when you left that one out and chose nothing else here |
| The other {number} sound tracks | lazymkv asks about some tracks only, and these are the ones it has no doubt about. They are folded away; a press opens them |
| The other sound track | the same, when it is only one |
| The other {number} subtitle tracks | the same for subtitles |
| The other subtitle track | the same, when it is only one |

### Your answer

Up to three tracks are named: "Your answer: the first track is kept, the second is left out." More are counted, the
folded ones too: "Your answer: 5 tracks are kept, 1 is left out. The third plays first." From the eleventh on a track
has no word for its place, so it is counted as well.

Your answer to one track can sometimes change what lazymkv does with another one. Then only the tracks that you answered
are named or counted: "Your answer: the second track is left out. lazymkv chooses the others by itself."

| Text | When |
|---|---|
| the {which} track is kept | the first of up to three tracks |
| the {which} track is left out | the same |
| the {which} is kept | the others of them |
| the {which} is left out | the same |
| {number} tracks are kept | the tracks are counted |
| 1 track is kept | the same |
| {number} are left out | after how many are kept |
| 1 is left out | the same |
| {number} tracks are left out | there are more than three tracks, and none is kept |
| 1 track is left out | the tracks are counted, and it is only this one |
| the {which} plays first. | after that, when you chose the track that plays first |
| track {number} plays first. | the same from the eleventh track on |
| lazymkv chooses the others by itself. | at the end, when your answer can change what lazymkv does with the tracks that you did not answer |

## There is already a file with this name

| Text | When |
|---|---|
| {size}, from {date} | under the name of the file that is there: its size and the day it was last changed ("58 GB, from 12/24/2026"); the size alone when the day is not known |
| both files are kept. | after "Your answer:", for "Both." |
| the new file takes the place of the old one. | the same, for "The new one." |
| the old file stays. | the same, for "The old one." |

## The copy may be damaged

| Text | When |
|---|---|
| the copy is used as it is. | after "Your answer:", for "Use it anyway." |

For "Delete this copy." it says "this copy is deleted.", as above.

## Play

| Text | When |
|---|---|
| Play {video} | opens the video in your own player: "Play video 1" |
| Play the movie | the same, on a disc with one video |
| In your player this is sound track {number}. | under the button at a sound track: which one to pick in the player to hear it |
| In your player this is subtitle track {number}. | the same at subtitles |
| If Windows asks which app to use, choose your video player. | under the button, once you pressed it; not when lazymkv could not open the file |
| Did the video not open? The file is here: {path} | below that; when lazymkv could not open the file, only the path stands there |
| Copy | copies the place of the file |
| Copied | after the two buttons, once the path was copied |
| Show it in its folder | opens the folder with the file |
| lazymkv could not open the file. | the file is gone, or Windows did not open it or its folder |
| These videos can be played once lazymkv has taken them from the copy. | the whole disc was copied, and lazymkv knows no file in the copy that a player can open, as with every DVD; the videos have no button yet |
| This video can be played once lazymkv has taken it from the copy. | the same, on a disc with one video |

## Look it over

The last page says what will happen, before anything is sent. The movie has a part of its own, and so has each other
version of it that you keep. Above each part stands the movie, and under that the year and the length: "1994, 2 h 12
min". When the disc has several videos, the number of the video stands before that: "Video 2, 1994, 2 h 26 min". Extras
go to your library too. They have no part of their own, and the first part says how many there are.

### Around the videos

| Text | When |
|---|---|
| This goes to your library. Nothing is sent before you press the button. | above the videos |
| Nothing is sent before you press the button. | in its place, when no video is chosen yet, or when your answers delete the copy. In the second case "This copy is deleted." stands before it |
| {video}: {sentence} | above that, when lazymkv has something to say about a video that you leave out: "Video 2: The file that was in the way is gone." The same at "File", when you chose "The old one." for one of several videos: "Video 1: The old file stays." |
| lazymkv remembers your answers for this disc. | under the videos, when lazymkv asked about the disc itself: which movie it is, its videos, its sound or its subtitles |
| lazymkv takes these videos from the copy now. It may ask about their sound or subtitles after that. | under the videos, when the whole disc was copied |
| lazymkv takes this video from the copy now. It may ask about its sound or subtitles after that. | the same, for only one video |

### The lines of a video

| Text | When |
|---|---|
| Movie | which movie it is: "Seven Quiet Kettles, 1994". Only when lazymkv asked for it |
| Folder | your library and the folder in it: "Movies, Seven Quiet Kettles (1994)". When you chose another folder than lazymkv had, only the folder: "Seven Quiet Kettles (1995)". When lazymkv looks for the folder once more, it says "lazymkv looks for the folder again.", as above. Not there while no movie is chosen, nor while lazymkv has no folder for movies |
| Version | the movie or another version, and what becomes of the disc's other videos |
| Sound | the sound tracks that are kept, in the order in which your player lists them |
| Subtitles | the same for subtitles |
| Left out | how many tracks are not kept |
| File | the name of the new file, when lazymkv knows it already. When a file was in its way and is gone now, that stands here too |
| Copy | that the copy of the video may be damaged, when you chose "Use it anyway." |
| Change | the button at each line that has a question; opens that question |
| Change the {row} | a screen reader says this for that button: "Change the folder" |
| Change the {row} of {video} | the same, when you keep several videos: "Change the sound of video 2" |
| Nothing is chosen yet. | in a line whose question has no answer |
| The movie that you chose. | at "Movie", when lazymkv did not look up its name yet |
| In your folder for movies. | at "Folder", when lazymkv finds the right folder by itself later |
| The movie. | at "Version" |
| The {name}. | the same, for another version: "The Extended Cut." |
| A video of {length} is left out. | after that, at the first video: what does not go to your library. For more than one it says "2 videos are left out." |
| A video is left out. | the same, when lazymkv does not know how long it is |
| A video of {length} is an extra. | the same, for a video that goes beside the movie, also when lazymkv did not ask about it. For more than one it says "3 videos are extras." While no video is chosen as the movie, it stands above |
| A video is an extra. | the same, when the page does not know how long it is |
| A video without an answer is kept as an extra, unless it only repeats another video. | you keep extras, the whole disc was copied, and you left a video without an answer |

### The tracks of a video

A track has its language and the number of speakers, or the number of its lines: "English, for 8 speakers." or
"English, 1,224 lines."

| Text | When |
|---|---|
| It plays first. | after the sound track that your player starts with |
| The player turns it on by itself. | after subtitles that your player shows without being asked |
| lazymkv chooses which sound track plays first. | under the sound tracks, when you left out the one that played first and chose no other |
| No sound track is kept. | every sound track is left out |
| No subtitles are kept. | the video has subtitles, and none is kept |
| lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure. | in place of the tracks, when lazymkv did not look at them yet for this answer: after a copy of the whole disc, for another movie, or for a video that it wanted to leave out |
| lazymkv does what you answered, and chooses the other sound and subtitles by itself. | in its place, when you answered about one of the tracks |
| {sound} and {subtitles} | at "Left out": "2 sound tracks and 1 subtitle track." One of the two can stand alone |
| {number} sound tracks | in that line |
| 1 sound track | the same |
| {number} subtitle tracks | the same |
| 1 subtitle track | the same |

### The file

| Text | When |
|---|---|
| The file that is there is replaced. | after the name of the file, when you chose "The new one." It has a mark |
| Both files are kept: {name}. | when you chose "Both.": the name of the new file. When lazymkv does not know that name, it says "Both files are kept." |

### The copy

| Text | When |
|---|---|
| It may be damaged, and is used as it is. | at "Copy", when you chose "Use it anyway." |

### The button

| Text | When |
|---|---|
| Put it in my library | sends your answers. While they delete the copy, the button says "Delete this copy" |
| Go on | the same, when the whole disc was copied |
| Before that: {missing} | beside the button, which waits until this has an answer: "Before that: Pick a folder from the list, or make a new one." When lazymkv has no folder for movies, "There is no folder for movies yet." stands there alone |
| Go to the question | opens the question that has no answer |
| Choose a folder for movies | in its place, when lazymkv has no folder for movies; opens that step of the set-up. It is not there yet: it comes with the set-up |

## Are you sure?

lazymkv asks once more before it deletes a copy or replaces a file.

### Before a copy is deleted

It begins with the texts of the status page: "Delete the copy of Seven Quiet Kettles? This frees 61 GB. To have the
movie, you need to put the disc in again and copy it once more." When the movie is in your library already, the last
sentence is "The movie in your library stays." When you chose that replaced files are kept for 0 days, the older files
are deleted too, and that sentence is the status page's as well.

| Text | When |
|---|---|
| To have it in your library, you need to put the disc in again and copy it once more. | in place of the sentence about the movie, while nobody knows whether the disc is a movie or a show |
| To have what is not there yet, you need to put the disc in again and copy it once more. | after "The movie in your library stays.", when your library does not have all that you keep of the disc: one of several videos, or the extras |
| {count} older files that lazymkv moved aside stay until {day}. | this disc took the place of files in your library, and lazymkv still has the old ones: "2 older files that lazymkv moved aside stay until 5 January." |
| 1 older file that lazymkv moved aside stays until {day}. | the same, for one file |
| lazymkv remembers that this disc is the movie {title}. | you chose "Delete this copy and remember the movie." |
| lazymkv remembers that this disc is the show {title}. | the same, for a show |
| lazymkv remembers which movie this disc is. | the same, when lazymkv did not look up its name yet |
| lazymkv remembers which show this disc is. | the same, for a show |
| Delete | deletes the copy |
| Keep it | goes back, and nothing is deleted |

### Before a file is replaced

What becomes of the old file stands on [the other page](review-words.md): "The old file is moved aside and kept until
5 January, then deleted."

| Text | When |
|---|---|
| Replace the file that is there? | you chose "The new one." |
| The file is "{name}". | after that, when the disc has files in the way for more than one video |
| Replace it | takes your answer |
| Go back | goes back to the question, and the file stays |

## On the status page

When the page of a disc has ended, the status page opens and says at its top what happened.

| Text | When |
|---|---|
| Thank you. lazymkv goes on with {title}. | you pressed "Put it in my library" or "Go on", and lazymkv took your answers |
| The copy of {title} is deleted. | you deleted the copy, or somebody did it in another place while its page was open |
| {title} needs no answer any more. | somebody answered the disc in another place, lazymkv went on by itself, or it does not know the disc any more |
| Answer the next one: {title} | the button after that, when another disc waits for an answer: "Answer the next one: Marmalade Station" |
