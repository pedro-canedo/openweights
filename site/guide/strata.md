# Giant models with Strata

llama.cpp runs a model when it fits on the graphics card, or on the card plus
RAM. [Strata](https://github.com/Niko1221/Strata) goes further: it splits each
model **across the card, RAM and SSD**, keeps the experts the model uses most
close to the card, and reads the rest from disk when needed. That lets
mixture-of-experts models with tens to hundreds of billions of parameters —
Qwen3.8-Flash-Next, Qwen4-35B-A3B, Inkling 2 Mini, Ling-3.2, Hy4-Flash —
answer on an ordinary PC.

In OpenWeights it is a **second engine**, next to llama.cpp. You install
nothing separately, open no terminal and pick no engine: you pick the model,
and the app starts the right engine.

## When it is worth it

- **Use Strata** for the large models it offers. A Qwen4-35B-A3B or an
  Inkling 2 Mini runs better on it than as GGUF on a 12 to 24 GB card, because
  only the experts in use stay on the card.
- **Stay on llama.cpp** for everything else: Hugging Face GGUFs, small models,
  quantizations you already know. llama.cpp remains the default engine.

## What your computer needs

| Card | System |
|---|---|
| NVIDIA (CUDA 12 or 13, driver 575 or newer) | Windows and Linux |
| AMD (HIP: RDNA 2, RDNA 3, RX 9070) | Windows and Linux |
| AMD Strix Halo | Linux |
| Intel Arc (SYCL) | Windows and Linux |
| Apple Silicon (Metal) | macOS |

There is no Strata engine for CPU only, for Vulkan or for Intel Macs. On those
machines Discover says so in one sentence, and Hugging Face models keep running
on llama.cpp.

## From Discover to chat

1. Pick **Strata** in the engine picker at the top of the sidebar (or in the
   welcome window), and open **Discover**: it already opens on the **Strata ·
   giants** catalog. Click **Show the models**. The first time, the app downloads the Strata program (40 to
   90 MB, depending on the system), once.
2. Each family shows its sizes with Strata's own verdict for this machine:
   - **Recommended**: the size Strata's memory rule picks for your card and
     RAM — it is what the welcome window suggests;
   - **Fits**: the model fits in the card plus RAM;
   - **May run slower**: part of it will be read from the SSD, or Strata warns
     that the size is large for this machine (the warning shows when you hover
     the badge).
   Reading from the SSD, everything runs; what changes is the speed.
3. **Download and chat** first shows the download size, the free space and the
   expected time. The first download also brings Strata's engine for your card
   (up to 800 MB; a few MB on a Mac).
4. The bar shows how much has arrived and the speed. If nothing arrives for 3
   minutes, the row says the download stopped, with **Retry** (which continues
   from what already arrived) and the log. The download takes 10 to 90 minutes
   and does not hold the screen. When it
   ends, the chat opens with the model — or, if you are on another screen, a
   notice takes you there. Cancelling keeps what already arrived; downloading
   again continues from there.

## Chatting

Strata models show up in the chat's model picker with a **Strata** tag. When
you pick one, the app starts the engine and the bubble shows the load with its
time and stage. The first load takes a minute or two; later ones, less.

Strata uses the whole card. So **one engine at a time**: picking a Strata model
unloads what llama.cpp had on the card, and going back to a GGUF stops Strata.
The status bar shows which one is running.

If loading fails, the card in place of the answer gives the reason, offers to
try again and shows Strata's log.

## Using it from other programs

With a Strata model running, **Local Server** shows the address, the key and
the model name, each with a copy button. The server speaks the OpenAI API
(`/v1/chat/completions`, `/v1/responses`) and the Anthropic one
(`/v1/messages`), and only accepts connections from this machine. The key stays
the same when you switch models.

OwCLI and AgenticOw see the Strata model on their own while it is running,
with the `strata:` prefix.

## Updates

Strata ships versions every few days, and the app keeps it **up to date on its
own** — program and card engine — a little after opening, when nothing is
running. In **Settings → Strata** you can turn that off, check for an update
right away or uninstall.

Every update is checked before it runs: the version list is signed (Ed25519)
and verified with a key built into the app, and each package is checked by the
size and sha256 in that list. A list older than the last one accepted is
refused.

## Where the files live

| What | Where |
|---|---|
| Strata's program, card engine and logs | `strata/` in the app's data folder |
| Strata models | `Strata/` inside the models folder |

Strata runs isolated: the folders it would use in your user profile
(`%APPDATA%`, `%LOCALAPPDATA%`, `~/.config`) are redirected into `strata/`.
Uninstalling in **Settings → Strata** deletes the program and the engine;
ticking the option takes the models too.

## Privacy and credits

Strata sends no telemetry. Downloads come only from Strata's releases on GitHub
and from the models on Hugging Face.

Strata is an open project by Niko1221, under the MIT license. The catalog and
download plan texts come from Strata itself, in English. Each model has its own
license, shown before downloading.

## Not yet

- **Optimize for this PC** (Strata's calibration, which can take hours) has no
  button in the app yet; models run with the default settings.
- Using a GGUF already on disk with Strata, without downloading again, is left
  for a later version.
