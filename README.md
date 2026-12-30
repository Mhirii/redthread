# Redthread

A detective board for performance test results. Upload a JTL and a JMX, and Redthread works out how the script behaves, checks SLAs, finds incidents and builds a board to investigate them.

Rust backend, React front end. In early development.

- [What it is](docs/product.md)
- [Architecture and repo layout](docs/architecture.md)
- [Tasks and status](docs/tasks.md)
- [How the work is done](docs/development.md)

## Install

You need Docker with Compose, and this repo on the machine. No version is published yet, so the first start builds the image, which takes a while.

1. Go to the `deploy` folder and copy the settings file:

   ```sh
   cd deploy
   cp .env.example .env
   ```

2. Fill in the five values at the top of `.env`. To try it on your own machine, `PUBLIC_URL` is `http://localhost:8080`. Make each of the others with `openssl rand -hex 32`.

3. Start it:

   ```sh
   docker compose up --detach
   ```

4. Create a workspace and the first person. The second command asks for a password, and shows it while you type.

   ```sh
   docker compose exec redthread redthread workspace create "My team"
   docker compose exec redthread redthread user add ada@example.com
   docker compose exec redthread redthread user set-role ada@example.com "My team" admin
   ```

5. Open `http://localhost:8080` and log in.

Everyone else is added the same way, with the role `view`, `edit` or `admin`. `docker compose exec redthread redthread user --help` lists the other commands.

`docker compose logs redthread` shows what it does, and why it doesn't start. If the network is taken, change `REDTHREAD_SUBNET` and `REDTHREAD_GATEWAY` in `.env`.

## Connect an AI

Claude Code can do a whole test for you: from the files to a board with the causes and a PowerPoint report. It works as you, and never shows anything to a client.

1. In a terminal, install the plugin from this repo. Claude Code reads it from that folder each time, so the folder has to stay:

   ```
   claude plugin marketplace add <the folder of this repo>
   claude plugin install redthread@redthread
   ```

2. Start `claude`, and give it the address and a token, once, with `/plugin configure redthread@redthread`. The address is the one in your browser, such as `http://localhost:8080`. Create the token on the sessions page, under "AI agents". For an agent that should work alone, also switch on "May accept suggestions" there. Without it, everything it finds waits for your yes on the board.

3. Start Claude Code again. `claude plugin list` and `claude mcp list` in a terminal show whether it is there and connected: "HTTP 401" means a wrong token, and "ECONNREFUSED" a wrong address or a server that isn't running. The same command as in step 2 changes both later.

The desktop app uses the same plugins on the same computer: after these steps, open a new session there.

| Then type | It |
|---|---|
| `/redthread:analyze-test <folder or ZIP>` | Uploads everything, finds the causes, fills the board and saves the report beside the files. It asks only for the limits, and only when neither you nor a file gives them |
| `/redthread:answer-requests` | Stays, and answers what you ask on the cards in the app, until you stop it |
| `/redthread:watch-folder <folder>` | Stays, and does the same with each new ZIP or folder that lands there. It asks nothing |
| `/redthread:check-script <script.jmx>` | Before a test: says what would make its results useless, with the lines to put right |
| `/redthread:run-test <script.jmx> [users, duration, limits]` | Checks the script, runs it with the JMeter of this computer, and does the rest up to the report. For any host other than this computer it asks before it starts |
| `/redthread:find-in-code <cause>` | In the folder of the tested application: finds the code behind a cause, and suggests what to change, with file and line |

Claude Code may ask before it uses a tool of Redthread. To allow them all for good, add this to `permissions.allow` in `~/.claude/settings.json`: `"mcp__plugin_redthread_redthread"`.

Or ask in your own words, such as "Why does the login fail in the last run?". The skills are in [skills/](skills/). Another agent connects as described in [mcp.md](docs/mcp.md).

## HTTPS

Redthread speaks plain HTTP and only answers on the machine itself. For anyone else to reach it, put your own proxy with HTTPS in front, and set `PUBLIC_URL` to the address that people type. With Caddy on the same machine, this is enough:

```
redthread.example.com {
	reverse_proxy 127.0.0.1:8080
}
```

Another proxy has to send `X-Forwarded-For`, or everyone shares one limit for failed logins. It also has to let through uploads of 8 MiB, and pass on the live updates of the board without holding them back.

**A proxy in a container** joins the network `redthread_outside`, with an address of its own, and reaches Redthread at `http://redthread:8080`:

```yaml
services:
  proxy:
    networks:
      redthread_outside:
        ipv4_address: 10.213.88.10
networks:
  redthread_outside:
    external: true
```

Then set `TRUSTED_PROXIES=10.213.88.10` in `.env`.

## Settings

All settings are in `.env`. After a change, run `docker compose up --detach` again. `docker compose run --rm --no-deps redthread all --help` lists every one. The Postgres password only counts at the first start.

**Your own wording.** `TEXT_FILE` names a JSON file with the lines to replace, as described in [architecture.md](docs/architecture.md#the-operators-own-text). Put `text.json` in the `deploy` folder, and next to it a `compose.override.yaml` that shows it to Redthread:

```yaml
services:
  redthread:
    volumes:
      - ./text.json:/etc/redthread/text.json:ro
```

Then set `TEXT_FILE=/etc/redthread/text.json` in `.env`. After changing the text, run `docker compose restart redthread`.

**Another S3 service.** Set `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET` and both keys. The bucket has to exist. The RustFS that comes with Redthread still starts, and stays empty.

## Disk space

Uploads stay in the volume `rustfs-data`. While a file is read, a copy lies on Docker's own disk: up to 4 files at once, each up to 5 GB. An analysis can need 20 GB more. `UPLOAD_LIMIT_GB` and `QUERY_DISK_GB` change these limits.

## Backup

In this order, so that every file the database names is in the copy:

```sh
mkdir -p backup
docker compose exec -T postgres pg_dump --username redthread --format custom redthread > backup/redthread.dump
docker compose exec -T rustfs tar -cf - -C /data . > backup/files.tar
cp .env backup/settings
```

With another S3 service, copy its bucket in place of the second line. The copies hold passwords and test results, so move them somewhere safe. Git and the image build leave the folder `backup` out.

## Update

Make a backup first. Then get the new version of this repo and build it:

```sh
git pull
docker compose up --detach --build
```

Once versions are published, set `REDTHREAD_VERSION` in `.env` instead of building, log in once with `docker login ghcr.io`, and run `docker compose up --detach`.

Stopping takes up to 45 seconds, because running requests and jobs get to finish. `docker compose down` keeps the data. Adding `--volumes` deletes it for good.

## File storage

Redthread needs a bucket on any S3-compatible storage. Set it up like this:

- **Without versions.** Obliterating a project deletes its files, but not older versions of them. RustFS keeps none unless told to.
- **With a rule that deletes unfinished uploads** (`AbortIncompleteMultipartUpload`). A crash in the middle of an upload can leave parts that no list shows. Give the rule more days than `UPLOAD_RETENTION_DAYS`, which is 7 unless you change it.
