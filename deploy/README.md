# Web version on an Ubuntu server

The browser version has the same screens and the same Rust code as the desktop app. Files are
uploaded to the server; exports are saved through the browser. Projects, presets and the library
live on the server, so they are shared by every device that logs in.

## Install

```bash
sudo apt install docker.io docker-compose-v2 nginx certbot python3-certbot-nginx
git clone https://github.com/maruf89/label-layout.git && cd label-layout
cp .env.example .env && nano .env          # set LABEL_PASSWORD (openssl rand -base64 24)
sudo docker compose up -d --build          # the first build takes several minutes (or `pull`, once the image is published)
```

Then point a DNS name at the server and follow the comments in `nginx.conf.example`.
**Use it only over HTTPS**: the password is sent with every request.

Update: `git pull && sudo docker compose up -d --build`. Data is kept.

Back up: `sudo docker compose cp label-layout:/data ./label-backup`

## Keeping Docker's ports closed

- Docker publishes ports with its own firewall rules, so **UFW does not block them**. Always
  publish as `127.0.0.1:PORT:PORT`, as `docker-compose.yml` does.
- Check what the internet can reach: `sudo ss -tlnp`. Anything listening on `0.0.0.0` or `[::]`
  is public unless a firewall outside the server (your host's panel) blocks it. Expect only SSH
  (22) and the web server (80, 443), plus services you chose to expose.
- Never open Docker's control port (2375/2376). Whoever can talk to Docker controls the server;
  the same goes for users in the `docker` group.

## Plugin for another site

To mount this inside another site (for example at `https://sales.example.com/pll/label-layout/`) and
let that site's backend print and open these screens, follow [docs/PLUGIN.md](../docs/PLUGIN.md); the
nginx part is `nginx.plugin.conf.example`. With a password set it also works on its own, as below.

## Good to know

- One shared password, any user name (optional when used as a plugin). Passwords are checked at
  most once a second. After a restart the browser logs in again by itself.
- Uploaded PDFs and exports stay on the server until you delete them.
- Only one person should edit at a time: two people saving the same project overwrite each other.

## Run it on your own computer

`cp .env.example .env`, set the password, `docker compose up -d --build`, open
<http://localhost:8090>. Without Docker: `npm run build:web` then
`LABEL_PASSWORD=some-long-password cargo run --release -p web-server`.
