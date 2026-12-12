# Piano credits

live-keys' Piano, as a grand, plays the **Salamander Grand Piano V3** samples by **Alexander Holm**
(a Yamaha C5), through an SFZ adapted from the one in
[sfzinstruments/SalamanderGrandPiano](https://github.com/sfzinstruments/SalamanderGrandPiano)
(retuned version by Markus Fiedler, SFZ reconstructed by kinwie).

Both are licensed under the
[Creative Commons Attribution 3.0 Unported licence](https://creativecommons.org/licenses/by/3.0/).

Changes to the SFZ (`salamander.sfz`, compiled into live-keys): the key-release noises sound
when the key comes up (`trigger=release_key`), and controllers were added for brightness,
tuning and stereo width. The samples themselves are downloaded separately, unchanged.

As an upright it plays the **Upright Piano, Knight** samples of the **Versilian Community
Sample Library** (VCSL) by **Sam Gossner** and contributors
([sgossner/VCSL](https://github.com/sgossner/VCSL)), through an SFZ generated from VCSL's own
(`upright.sfz`, by `gen/upright.py`). Both are released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain): no credit is
required, and this is given anyway. Changes: its regions are selected by the Piano choice,
turned down 4 dB to match the grand, and the piano's controllers were added (dynamics,
brightness, release, key and pedal noise, tuning, stereo width).
