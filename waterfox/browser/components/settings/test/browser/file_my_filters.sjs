/* Any copyright is dedicated to the Public Domain.
 * http://creativecommons.org/publicdomain/zero/1.0/ */

function handleRequest(request, response) {
  const [action, load] = request.queryString.split("=");
  response.setHeader("Cache-Control", "no-store", false);
  const hosts = ["test1.example.com", "test2.example.com"];
  if (action === "hits") {
    response.setHeader("Content-Type", "application/json", false);
    response.write(
      JSON.stringify(hosts.map(host => Number(getState(`${load}:${host}`))))
    );
  } else if (action === "image") {
    const key = `${load}:${request.host}`;
    setState(key, String(Number(getState(key)) + 1));
    response.setHeader("Content-Type", "image/svg+xml", false);
    response.write(
      '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>'
    );
  } else {
    // Give every reload fresh image URLs so the image cache cannot mask a rule change.
    const id = Number(getState("load")) + 1;
    setState("load", String(id));
    response.setHeader("Content-Type", "text/html; charset=utf-8", false);
    response.write(
      `<!doctype html><title>My Filters publisher</title><body data-load="${id}">`
    );
    for (const host of hosts) {
      response.write(`<img src="https://${host}${request.path}?image=${id}">`);
    }
  }
}
