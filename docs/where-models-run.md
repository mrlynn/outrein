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
- **You can allow one server.** Turn on **Let Outrein use it by itself** under the server, and Auto and the work above may use it. There is no such switch for Ollama's cloud models.
- **An agent from a plugin can't send you to the cloud.** If it names a cloud model that isn't the chat's own, it is refused.
- **No surprise fallback.** When your usual model isn't there, Outrein picks one that isn't in the cloud, or none.

In the code this is `src-tauri/src/place.rs`. Work a person started is marked with `place::asked`, and `AppState::client_for` refuses a cloud model without that mark. New background work is therefore refused until someone decides otherwise.

## Keys

API keys for model servers are kept in the macOS Keychain, under the service `com.outrein.app`. Outrein's database holds only the name of the entry. Settings shows that a key is saved, not the key. **Forget key** removes it once you save. Backups never include keys.
