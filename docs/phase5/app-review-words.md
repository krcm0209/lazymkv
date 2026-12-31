# What the page with the questions says

When lazymkv is not sure about a disc, it asks you. This page has the texts that the app itself puts around those
questions, so that you can read them all once. The first column is the text, letter for letter. The second one says
where or when it shows.

What a question asks and why, what each answer does and what is still missing is on
[a page of its own](review-words.md). A few texts are the same as on the status page and are listed
[there](app-status-words.md): the buttons "Delete this copy" and "Try again", and "One moment" while the app waits.

A word in braces, such as `{title}`, stands for something that changes. The titles in the examples are made up.

This is not all of it yet. The last page, and the questions before something is deleted or replaced, get their texts
here as they are built.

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
| Question {number} of {all}. {question} | a screen reader reads this of the sign |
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
| lazymkv is busy at the moment. | the app asked for too much in a short time; beside it stands "Try again" |
| Your answers are kept. | lazymkv does not run or can't be reached; before it stands what the status page says about that |
| This disc has a question that this app does not know. Restart lazymkv. | lazymkv was updated, and this window is still the old one |

## Which movie or show is this?

| Text | When |
|---|---|
| Look it up | beside each movie or show; opens its page on themoviedb.org in your browser |
| Look up {title}, {year}, in your browser | a screen reader says this for that button |
| Look up {title} in your browser | the same, for one without a year |
| Not in the list? Search by name | above the search |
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
| Theatrical Cut | the same |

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
| These lines are from the same moments of the movie. | above the tracks, when at least two of the tracks that it asks about show lines, so that you can compare them |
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
| Did the video not open? The file is here: {path} | under the button, once you pressed it |
| Copy | copies the place of the file |
| Copied | in its place after that |
| Show it in its folder | opens the folder with the file |
| lazymkv could not open the file. | Windows did not open it |
| These videos can be played once lazymkv has taken them from the copy. | the whole disc was copied, and lazymkv knows no file in the copy that a player can open, as with every DVD; the videos have no button yet |
