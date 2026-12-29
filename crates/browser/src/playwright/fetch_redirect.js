// From playwright-php/playwright-symfony (PlaywrightKernelClient), MIT,
// Copyright (c) 2025-present Simon André & Playwright PHP.
//
// Playwright does not give the second request of a redirect to a handler.
// The kernel answers a redirect of fetch() with a header, and this script
// makes the next request.
(() => {
    const nativeFetch = window.fetch.bind(window);
    const withRedirectedFlag = (response, url) => new Proxy(response, {
        get(target, property) {
            if (property === 'redirected') {
                return true;
            }
            if (property === 'url') {
                return url;
            }
            const value = Reflect.get(target, property, target);
            return typeof value === 'function' ? value.bind(target) : value;
        },
    });

    window.fetch = async (input, init) => {
        let request = new Request(input, init);
        for (let redirects = 0; redirects <= 10; ++redirects) {
            const preservedRequest = request.clone();
            const response = await nativeFetch(request);
            const location = response.headers.get('X-Playwright-Redirect');
            if (!location) {
                return redirects === 0 ? response : withRedirectedFlag(response, request.url);
            }
            if (redirects === 10) {
                throw new TypeError('Maximum redirect count exceeded');
            }

            const status = Number(response.headers.get('X-Playwright-Redirect-Status'));
            const changeToGet = (status === 303 && preservedRequest.method !== 'GET' && preservedRequest.method !== 'HEAD')
                || ((status === 301 || status === 302) && preservedRequest.method === 'POST');
            const headers = new Headers(preservedRequest.headers);
            const method = changeToGet ? 'GET' : preservedRequest.method;
            if (changeToGet) {
                headers.delete('Content-Length');
                headers.delete('Content-Type');
            }
            request = new Request(location, {
                body: method === 'GET' || method === 'HEAD' ? undefined : await preservedRequest.blob(),
                cache: preservedRequest.cache,
                credentials: preservedRequest.credentials,
                headers,
                keepalive: preservedRequest.keepalive,
                method,
                mode: preservedRequest.mode,
                redirect: preservedRequest.redirect,
                referrer: preservedRequest.referrer,
                referrerPolicy: preservedRequest.referrerPolicy,
                signal: preservedRequest.signal,
            });
        }
    };
})();
