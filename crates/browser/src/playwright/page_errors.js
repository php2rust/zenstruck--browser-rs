// Gives the errors that no script caught, with their stacks.
(() => {
    const report = (error, message) => {
        const isError = error instanceof Error;
        window.__playwrightPageError(isError ? (error.stack || `${error.name}: ${error.message}`) : String(error ?? message));
    };
    window.addEventListener('error', event => {
        if (event instanceof ErrorEvent) {
            report(event.error, event.message);
        }
    });
    window.addEventListener('unhandledrejection', event => report(event.reason, ''));
})();
