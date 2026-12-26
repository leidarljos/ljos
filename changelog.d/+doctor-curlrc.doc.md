The troubleshoot page says `ljos doctor` runs its crates.io lookup as
`curl -q`, so a proxy or CA bundle kept only in a curlrc does not
reach it, and names the environment variables that still do.
