// A pass-through TCP hop in front of an agent backend stand-in, for spike runs:
//
//   node harness/cursor/proxy.js <listen port> <upstream host:port>
//
// It forwards bytes both ways, so it carries HTTP/1.1 JSON calls and HTTP/2
// Connect-RPC streams alike, exactly as the CLI speaks them. It proves the real CLI
// accepts a local endpoint in front of its backend; a Cursor-aware gateway would
// replace it with protocol parsing.
const net = require("net");

const [listen, upstream] = process.argv.slice(2);
const [host, port] = upstream.split(":");

net
  .createServer((client) => {
    const server = net.connect(Number(port), host, () => {
      client.pipe(server);
      server.pipe(client);
    });
    server.on("error", () => client.destroy());
    client.on("error", () => server.destroy());
  })
  .listen(Number(listen), "127.0.0.1", () => console.log(`proxy listening on 127.0.0.1:${listen} -> ${upstream}`));
