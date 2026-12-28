# Where models run

Outrein is made for models on your own Mac. You can also use a model on another computer, or in the cloud, by adding its server in **Settings › Models**. Outrein never does that for you.

| Place | What counts | Shown as |
|---|---|---|
| This Mac | The built-in engine, and servers at `localhost` | Nothing in the menu, "This Mac" in Runs |
| Your network | Private addresses, names without a dot, `.local`, `.lan`, `.home`, `.internal`, and Tailscale | **On your network** |
| The cloud | Every other address, and models Ollama passes on to its cloud (`:cloud`, `-cloud`) | **Cloud** |

Outrein goes by the address. A server of your own behind a public name counts as the cloud, because Outrein can't tell the difference.

## What may leave your Mac

- **A cloud model answers when you pick it and send something.** That covers chats, Quick Ask, and tests you start yourself, including commands you type with `outrein`. The whole chat goes to it, with any files the model opens while it works.
- **Work that goes on without you stays home.** Goals, sleep and Ratchet refuse a cloud model before they start. A model on your own network is fine if you chose it for that work.
- **Auto stays on this Mac.** It leaves other computers alone, yours included.
- **You can allow one server you added.** Turn on **Let Outrein use it by itself** under the server, and Auto and the work above may use it. There is no such switch for Ollama's cloud models, or for a provider you connected, which charges for each reply.
- **An agent from a plugin can't send you to the cloud.** If it names a cloud model that isn't the chat's own, it is refused.
- **No surprise fallback.** When your usual model isn't there, Outrein picks one that isn't in the cloud, or none.

In the code this is `src-tauri/src/place.rs`. Work a person started is marked with `place::asked`, and `AppState::client_for` refuses a cloud model without that mark. New background work is therefore refused until someone decides otherwise.

## Bigger models from your own cloud account

Everything in Outrein works without this. For a job that needs a larger or faster model, open **Settings › Models › Bigger models in the cloud** and choose **Connect OpenRouter**. Outrein runs no service of its own and adds nothing to the price. Requests go straight from your Mac to OpenRouter, and you pay OpenRouter for what you use.

![The cloud section in Settings, with OpenRouter connected](screenshots/cloud/settings-light.png)

**Signing in.** Your browser opens to sign in or make an account. OpenRouter then hands Outrein a key of its own, which goes into the Keychain. Outrein never sees your password. If you already have a key, choose **I have a key**.

**The monthly limit.** It starts at $5. Outrein asks OpenRouter how much the key has used this month, adds what each reply costs, and sends nothing more once the limit is reached. The reply that crosses the line still finishes. OpenRouter's sign-in can't set a limit for you, so this one is Outrein's own. For one that OpenRouter enforces too, follow **set a limit at OpenRouter** and set it on the key.

**What the hosts may do.** Every request asks OpenRouter for hosts with zero data retention that don't train on what they get (`provider: {"zdr": true, "data_collection": "deny"}`). When nobody offers the model that way, the request fails. This also goes for OpenRouter added by hand as a server. Outrein relies on OpenRouter and its hosts to keep that promise.

**Your memories stay here.** Memories, About you, the sleep note and the dream journal are left out for these models, unless you turn on **Send my memories and About you along**. What the model saw shows that they were left out.

**Your calendar, reminders and contacts are asked about.** What a model here read from them is held back until you say yes, as [Connect apps](connect-apps.md) explains. What Pip already wrote about them is part of the chat and goes along.

**Which models.** GLM 5.3 Flash and GLM 5.3 to start with, because they did well in Outrein's own [job kits](kits.md). **Add a model** searches the rest that can use tools and keep nothing. Prices are shown for each.

### One job at a time

When a model here gets stuck, or falls short at something it measured as weak at, Pip can offer to send that one job to the cloud. The card says which model, a guess at the cost, and **What gets sent?** A bigger model on your Mac is always offered first. Each yes covers one job: your next message goes back to the model the chat was using. Turn the offers off with **Let Pip suggest it when a model here falls short**.

![Pip offering to send one job to the cloud](screenshots/cloud/offer-light.png)

The guess takes the tokens the last turn read and wrote, at the cloud model's price, with twice the writing because bigger models think more. It can be off. The real cost is shown under the reply and in Runs.

### Choosing one yourself

Once an account is connected, every list you choose a model from ends with **More from OpenRouter…**: the chat's model menu, an assistant's model, a project's, the comparisons and tests, and the model choices in Settings. Search, look at the price, and choose. The model is used there and joins your other lists. **Models in your picker** in Settings takes it out again.

![Choosing a model from OpenRouter](screenshots/cloud/more-light.png)

- **In a chat,** it answers every message until you pick another.
- **For an assistant,** every message to it is paid for, and the editor says so. The monthly limit covers it all.
- **Test** in the assistant editor shows a guess at the cost first. It goes by what GLM 5.3 and GLM 5.3 Flash read and wrote on the same jobs, so a model that thinks more costs more.
- **Sleep and Ratchet don't list them,** because work that goes on without you never spends money.

Prices are in dollars for a million tokens, first what the model reads, then what it writes.

**Leaving.** **Disconnect** removes the key and these settings from Outrein. The key itself works until you delete it at OpenRouter, which Outrein links to.

In the code this is `src-tauri/src/hosted.rs`. A provider is one entry in `PROVIDERS`, so another one with OpenAI's API and a sign-in like this can be added there.

## Keys

API keys for model servers are kept in the macOS Keychain, under the service `com.outrein.app`. Outrein's database holds only the name of the entry. Settings shows that a key is saved, not the key. **Forget key** removes it once you save. Backups never include keys.
