// The install boxes: the buttons change the command, and Copy puts it on the clipboard.
const WAYS = {
	npm: ["$", "npm install -g ezcode-cli"],
	curl: ["$", "curl -fsSL https://get-ezcode.pages.dev/install.sh | sh"],
	windows: [">", "irm https://get-ezcode.pages.dev/install.ps1 | iex"],
};

for (const box of document.querySelectorAll(".get")) {
	const ways = [...box.querySelectorAll("[data-way]")];
	const sign = box.querySelector("i");
	const command = box.querySelector("code");
	const copy = box.querySelector(".copy");
	const said = box.querySelector("[role=status]");
	let timer;
	const rest = () => {
		clearTimeout(timer);
		copy.textContent = "Copy";
		said.textContent = "";
	};
	for (const way of ways) {
		way.addEventListener("click", () => {
			for (const other of ways) other.setAttribute("aria-pressed", String(other === way));
			[sign.textContent, command.textContent] = WAYS[way.dataset.way];
			rest();
		});
	}
	copy.addEventListener("click", async () => {
		rest();
		try {
			await navigator.clipboard.writeText(command.textContent);
			copy.textContent = "Copied";
			said.textContent = "Copied to the clipboard";
		} catch {
			getSelection().selectAllChildren(command);
			copy.textContent = "Selected";
			said.textContent = "The command is selected. Copy it with your keyboard";
		}
		timer = setTimeout(rest, 2000);
	});
	box.classList.add("live");
}
