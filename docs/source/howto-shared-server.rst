:description: Serve every agent window of a machine from one ljos-mcp: the token, the service, the entry each runner takes, the check and an upgrade.
:cover: https://leidarljos.github.io/ljos/_static/og.png

===============================
Run one server for every window
===============================


Each window of a runner starts an ``ljos-mcp`` of its own.
On one machine, 27 of them held 823 MB.
One server on a loopback port can serve all windows.
It speaks Streamable HTTP, and a token keeps other users of the machine out.

Write the token
===============

The server reads its token from a file that only you can read.
It refuses to start when others can.

.. code:: console

   $ (umask 077; od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > ~/.config/ljos/mcp.token)
   $ wc -c < ~/.config/ljos/mcp.token
   64

Start the server
================

``systemctl --user edit --full --force ljos-mcp.service`` opens a new unit in the right place:

.. code:: ini

   [Unit]
   Description=One ljos-mcp for every window

   [Service]
   ExecStart=%h/.local/bin/ljos-mcp --listen 127.0.0.1:8762 --token-file %h/.config/ljos/mcp.token
   Restart=on-failure

   [Install]
   WantedBy=default.target

The server takes the tracker and the memory writer from ``~/.config/ljos/env``, as every ljos program does.
A variable you set in your shell only needs an ``Environment=`` line in the unit, such as ``Environment=LJOS_MCP_TOOLS=all``.

.. code:: console

   $ systemctl --user enable --now ljos-mcp.service
   $ journalctl --user -u ljos-mcp.service -n 1 -o cat
   ljos-mcp listening on 127.0.0.1:8762

A request without the token is refused, and the refusal names the server:

.. code:: console

   $ curl -s -D - -o /dev/null http://127.0.0.1:8762/mcp
   HTTP/1.1 401 Unauthorized
   content-type: text/plain; charset=utf-8
   www-authenticate: Bearer realm="ljos-mcp"

Point each runner at it
=======================

Two runners ask a command for the header, so the token stays in its one file.
Save this as ``~/.local/bin/ljos-mcp-header`` and make it executable:

.. code:: bash

   #!/bin/sh
   printf '{"Authorization": "Bearer %s"}\n' "$(cat ~/.config/ljos/mcp.token)"

Replace the ``ljos`` entry of each runner you use.

Claude Code, in ``~/.claude.json``:

.. code:: json

   {
     "mcpServers": {
       "ljos": {
         "type": "http",
         "url": "http://127.0.0.1:8762/mcp",
         "headersHelper": "~/.local/bin/ljos-mcp-header"
       }
     }
   }

Codex, in ``~/.codex/config.toml``.
The keys ``command``, ``args`` and ``env_vars`` are errors beside ``url``, so take them out:

.. code:: toml

   [mcp_servers.ljos]
   url = "http://127.0.0.1:8762/mcp"
   http_headers_helper = "~/.local/bin/ljos-mcp-header"

Grok, in ``~/.grok/config.toml``:

.. code:: toml

   [mcp_servers.ljos]
   url = "http://127.0.0.1:8762/mcp"
   bearer_token_file = "~/.config/ljos/mcp.token"

Cursor, in ``~/.cursor/mcp.json``, reads the token from a variable.
Export ``LJOS_MCP_TOKEN`` where your login shell sets its environment:

.. code:: json

   {
     "mcpServers": {
       "ljos": {
         "url": "http://127.0.0.1:8762/mcp",
         "headers": {"Authorization": "Bearer ${env:LJOS_MCP_TOKEN}"}
       }
     }
   }

Open a new window of the runner to use the entry.
``ljos onboard`` still sets up the hooks and the skill, and leaves an entry that names an address as it is.

Name the seat on a write
========================

One server has many callers, so it does not guess whose note it writes.
An agent passes ``seat`` with the name ``ljos seat`` prints.
The protocol text the server sends says so, and a write without it stores nothing:

.. code:: text

   ljos_note: pass `seat` in arguments (`LJOS_SEAT` applies to reads only). `ljos seat` prints the name.

A read needs no seat.
Calls of one seat run in the order they came, and no window waits for the calls of another seat.

Check it
========

The doctor asks each address once, without the token:

.. code:: console

   $ ljos doctor --all | grep 8762
   ok  mcp http://127.0.0.1:8762/mcp answers for /home/you/.claude.json, /home/you/.codex/config.toml

When nothing answers there, the row starts with ``no`` and the doctor exits 1.
``systemctl --user status ljos-mcp.service`` then says why the server ended.

Upgrade
=======

An upgrade needs no restart:

.. code:: console

   $ ljos upgrade
   $ journalctl --user -u ljos-mcp.service -n 2 -o cat
   ljos-mcp listening on 127.0.0.1:8762
   ljos-mcp listening on 127.0.0.1:8762

The server looks for a new ``ljos-mcp`` in its place every five seconds.
At the first moment without a request it runs the new one in its own process, on the same socket.
A client's session ends with the old server, and the client opens a new one on its next call.

A socket unit also keeps the port open while you restart the service by hand.
``systemctl --user edit --full --force ljos-mcp.socket`` opens it:

.. code:: ini

   [Socket]
   ListenStream=127.0.0.1:8762

   [Install]
   WantedBy=sockets.target

.. code:: console

   $ systemctl --user stop ljos-mcp.service
   $ systemctl --user enable --now ljos-mcp.socket

The first call then starts the service.

:doc:`MCP tools <reference-mcp>` lists every flag of the server and what it answers.
