// Parallel PUTs commit in arbitrary order server-side, so a stale layout could land last and resurrect a closed window.
export function createSerialSaver(send) {
    let inflight = null;
    let again = false;

    return function save() {
        if (inflight) {
            again = true;
            return inflight;
        }
        inflight = (async () => {
            try {
                do {
                    again = false;
                    await send();
                } while (again);
            } finally {
                inflight = null;
            }
        })();
        return inflight;
    };
}
