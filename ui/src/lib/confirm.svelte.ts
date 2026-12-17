// A promise-based confirmation dialog, rendered once by <ConfirmHost /> in the root layout.

export interface Ask {
	title: string;
	body: string;
	action: string;
	danger?: boolean;
}

class Confirmation {
	current = $state<(Ask & { resolve: (ok: boolean) => void }) | null>(null);

	ask(a: Ask): Promise<boolean> {
		this.current?.resolve(false);
		return new Promise((resolve) => (this.current = { ...a, resolve }));
	}

	answer(ok: boolean) {
		this.current?.resolve(ok);
		this.current = null;
	}
}

export const confirmation = new Confirmation();
export const confirm = (a: Ask) => confirmation.ask(a);
