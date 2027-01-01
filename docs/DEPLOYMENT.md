# Cloud server: plan and approval sheet

Status on 2027-01-01: **the owner approved a staging server, and it runs in Azure with
the full monthly limit.** It stopped itself when a first, small limit was used up. The owner talked to it with BMO on the home network. The phone's hotspot is not tested.

## Services

| Service | Plan | For | What happens at its limit |
|---|---|---|---|
| Azure Container Apps, Express (public preview), Canada Central | Azure for Students, no card | Runs the server and the voice | The subscription stops when its credit is used up |
| Cloudflare Workers AI | Workers Free, no payment method | `whisper-large-v3-turbo` hears, `gemma-4-26b-a4b-it` thinks | Further requests fail until 00:00 UTC |
| Cloudflare D1 | Workers Free | Counters, and the encrypted talk | Further requests fail until 00:00 UTC |
| GitHub Container registry and Actions | Free for public repositories | Builds and keeps the image | Not used while BMO runs |

Addresses are the ones that the providers give out. There is no domain, no website, and no
separate log or monitoring service.

Sources:
[Express](https://learn.microsoft.com/en-us/azure/container-apps/express-overview),
[its questions](https://learn.microsoft.com/en-us/azure/container-apps/express-faq),
[Container Apps billing](https://learn.microsoft.com/en-us/azure/container-apps/billing),
[Azure for Students](https://azure.microsoft.com/en-us/free/students),
[Workers AI prices](https://developers.cloudflare.com/workers-ai/platform/pricing/),
[its errors](https://developers.cloudflare.com/workers-ai/platform/errors/),
[D1 prices](https://developers.cloudflare.com/d1/platform/pricing/),
[GitHub Packages](https://docs.github.com/en/billing/concepts/product-billing/github-packages).

## What goes where

1. BMO sends up to 15 seconds of sound over HTTPS to Azure. Nothing is sent unless a
   finger holds the screen and somebody speaks. It leaves while the person is speaking, and if
   they cancel, Azure throws it away.
2. Azure sends the sound to Cloudflare, which returns text. Then it sends the text and the
   last eight messages, and gets an answer. Cloudflare lists both models with zero data
   retention.
3. Kokoro speaks the answer inside the container. The voice text goes nowhere else.
4. Azure sends every sentence to BMO as soon as it is ready.

| Data | Kept | Deleted |
|---|---|---|
| Recordings and spoken answers | Only in memory, for one turn | After the turn |
| The last eight messages | Encrypted in D1, until 30 minutes after the last question. The key is only in Azure | By "forget our talk", after those 30 minutes, or when the server next wakes up after that. D1 itself can restore older states for 7 days, still encrypted |
| Counters | Numbers in D1 | By hand |
| Logs | Only how long each step took and kinds of errors | Not stored |
| Azure's own list of changes to the account, such as "app created" | By Azure | After 90 days |

`BMO_TALK_MINUTES=0` switches the stored talk off and deletes what is there.

## Limits

The code refuses before a provider does. Limits can be lowered in the settings, but not raised.

| Limit | Free | Ours |
|---|---|---|
| Cloudflare neurons per day | 10,000 | 9,000 |
| Azure vCPU-seconds per month | 180,000 | 140,000 |
| Servers at the same time | | 1 |
| Turns at the same time | | 1 |

Before each request the worst case is taken from the counter in one step. If the counter cannot
be read, nothing is used. A question costs about 11 neurons, so Azure's time is the real
limit:

| Size | Time awake per day | Talks per day (3 minutes, then asleep after 5.5 to 7 minutes) |
|---|---|---|
| 4 vCPU, 8 GiB (recommended) | 19 minutes | 1.6 to 1.9 |
| 2 vCPU, 4 GiB | 39 minutes | 3.2 to 3.7 |

Every start costs two minutes more than the talk: one for waking up, and one that is counted
in advance. A talk of three minutes is about ten questions. Express lets the server sleep 5.5 to 7 minutes
after the last question, and ignores `cooldownPeriod`.

Azure's free share belongs to the whole subscription. If other container apps use it up, BMO's
time is paid from the student credit: at the list price in Canada Central about US$0.60 per
hour awake with 4 vCPU, and about US$5.90 per month at our limit, if the app stops itself as it should. When the credit is gone, every
project in the subscription stops. Check the other apps first, and set a lower
`BMO_MONTHLY_VCPU_SECONDS` before running `azure.sh` if needed.

When BMO's own share is used up, the server stops its own app with a role that allows only
that. BMO then shows the disconnected face until the owner runs `az containerapp start`.
Otherwise somebody who finds the address could keep the server awake with requests that it
refuses. The address also has a random name.

When the counter does not answer, BMO uses up what was already counted, at most one minute.
Then it refuses, and within another minute the app stops itself too. So a failure of D1 can also
make `az containerapp start` necessary. The server never creates its counters: if they are
lost, it refuses to work.

Three things are not counted exactly: the time before the program starts (one minute is
assumed), up to a minute while the counter does not answer, and a server that fails to start
again and again. If stopping fails too, the student credit
is used next, which is not the owner's money, and then Azure stops the subscription.

## Measured on the staging server

On 2027-01-01 from a computer at home, with 4 vCPU and 22 questions in a synthetic voice. The
phone's hotspot and BMO itself are not included.

| | |
|---|---|
| Wake up until ready | 6.4 s and 6.8 s (two tries) |
| First sentence is there, awake | 2.9 s in the middle, 1.5 to 7.7 s. Below 3 s in 13 of 22 |
| Silence between two sentences | None |
| Hearing (Cloudflare) | Mostly 0.4 to 2.5 s, once 6.2 s |
| Thinking (Cloudflare) | Mostly 0.3 to 1.3 s, once 4.3 s |
| Speaking the first sentence | 0.5 to 1.7 s |

The answers were right, the talk was still there after sleeping, and requests without the
secret were refused. At a limit that was too low on purpose the server refused requests, but
Azure refused its first try to stop itself (415, a wrong content type). With the second image
the app stopped itself two seconds after its start, as Azure's activity log shows.

With BMO on the home network, six questions: first sound 2.8 to 10.6 s after the finger left the
screen. Of this, connecting and sending took 1 to 3 s, and hearing took more than 4 s twice.

Then BMO sent the question while the owner spoke. With a server that was awake, everything
was sent within the same second as the finger left. Two questions: 11.2 s with a sleeping
server, and 6.9 s for a question of 7 s to a server that was awake. In the second, hearing
took 1.7 s, thinking 2.4 s, the voice 1.5 s, and the first sentence 1 s on its way. So 3 s is
not reached there.

Now BMO also starts to speak after half a second of sound, not after the whole first sentence.
Four questions: 8.6 s with a sleeping server, then 3.4, 3.4, and 3.5 s with one that was awake.
For the three awake requests, most of the delay came before the reply arrived, 3.2 to 3.3 s.
So 3 s is still not reached. There was no waiting between sentences.

## Measured on the developer's computer

In the unpacked image on Linux, with fewer processors, and with a stand-in for Cloudflare
that takes 0.6 s to hear and 0.7 s to think. **These two times are assumptions.** Azure's
processors can be slower. The way from BMO to the server is not included.

| Warm | 4 logical processors | 2 | 1 |
|---|---|---|---|
| First sentence is ready | 2.0 s | 2.3 s | 2.9 s |
| Silence between two sentences | 0.2 to 0.35 s | 0.9 to 1.0 s | 2.5 to 2.7 s |

| Cold | |
|---|---|
| Start until ready, files already in memory | 1.6 s alone, 2 to 6 s in the benchmark |
| The same, from this computer's slow disk | 34 to 42 s |
| Memory | At most 760 MB |

With local models: first sentence after 0.8 to 2.7 s, no silence between sentences.

Smaller voice models do not help: the official int8 version needs 477 instead of 671 MB but
takes twice as long (8.8 instead of 4.8 s for the same sentence on two logical processors),
and converting only the matrix parts saves 5 percent.

## Steps after approval

The owner does the steps marked with *. Never send a key in a chat.

1. \* Open Azure for Students and a Cloudflare account. Do not add a payment method to either.
2. \* In Cloudflare: create a D1 database, and a token with only *Workers AI: Read* and
   *D1: Edit*.
3. Push the tag `image-1`. GitHub builds the image. \* Make the package public.
4. \* `az login`, then run `backend/deploy/azure.sh`. It asks for the token without showing it,
   and creates the counters. If a step fails, it deletes the new Azure group again.
5. Test the server with synthetic speech only: answers, cold starts, limits, sleep time, and
   that the app stops itself with a small `BMO_MONTHLY_VCPU_SECONDS`.
6. Ask the owner again, then build with `BMO_SETTINGS=cloud.env` and flash.
7. Test on the phone's hotspot with both computers off.

## Way back

- BMO: flash commit `3b88d67`, or build without `BMO_SETTINGS`, and start the server at home.
- Azure: the file `undo-bmo-….sh` in `backend/.local`, which `azure.sh` writes. Cloudflare: delete the token and the database.
- GitHub: delete the package.

## Open risks

- Express is a preview. If it does not work, the same image runs on the usual plan, with a
  slower start, and there `scale.cooldownPeriod` sets the sleep time (default 300 s).
- The school can forbid its accounts to create apps or to use Canada Central.
- The public image contains eSpeak NG (GPLv3, unchanged, inside sherpa-onnx).
  `backend/SOURCES.txt` in the image says where its source is. This is not legal advice.
- A change of Azure's certificate authority needs a new firmware. Today it leads to
  DigiCert Global Root G2, which the firmware then trusts alone.
- A loaded token or secret can be read by everybody with access to the Azure account.
- Free plans change. Check the sources above before step 1.

## If Azure is too slow

| Option | Why not first |
|---|---|
| A voice of Cloudflare instead of Kokoro | No container, no cold start. But another voice |
| Oracle Always Free computer | Always awake. Needs a card, and idle computers are taken back |
| Hugging Face ZeroGPU | 5 GPU minutes per day, and no plain server on the free plan |
| The home computer | Works today, but has to stay on |
