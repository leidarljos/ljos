    {#- Towncrier 26.9.0 default.md with one change to entry links.
    The file is a Markdown code block, so the prose check skips it.
    Every line is indented four spaces.
    Every tag trims the whitespace before it.
    The indent never reaches the output.
    An entry's pull request links get a line of their own.
    Each link sits on its own line.
    Snapper puts them there once the entry ends with a full stop.
    After a sublist or an ordered list, a blank line comes first.
    The links then stay out of the list.
    An entry that opens with an ordered item puts the bullet on a line
    of its own, so the list nests under it. -#}
    {%- macro heading(level) -%}
    {{- "#" * ( header_prefix | length + level -1 ) }}
    {%- endmacro -%}
    {%- set newline = "\n" -%}
    {%- if render_title %}
    {%- if versiondata.name %}
    {{- heading(1) ~ " " ~ versiondata.name ~ " " ~ versiondata.version ~ " (" ~ versiondata.date ~ ")" ~ newline }}
    {%- else %}
    {{- heading(1) ~ " " ~ versiondata.version ~ " (" ~ versiondata.date ~ ")" ~ newline }}
    {%- endif %}
    {%- endif %}
    {{- newline }}
    {%- for section, _ in sections.items() %}
    {%- if section %}
    {{- newline }}
    {{- heading(2) ~ " " ~ section ~ newline }}
    {{- newline }}
    {%- endif %}
    {%- if sections[section] %}
    {%- for category, val in definitions.items() if category in sections[section] %}
    {%- set issue_pks = [] %}
    {{- heading(3 if section else 2) ~" " ~ definitions[category]['name'] ~ newline }}
    {{- newline }}
    {%- for text, values in sections[section][category].items() %}
    {%- set issue_pks = [] %}
    {%- for v_issue in values %}
    {%- set _= issue_pks.append(v_issue.split(": ", 1)[0]) %}
    {%- endfor %}
    {%- set issues_list = issue_pks | join("," ~ newline ~ "  ") %}
    {%- set ns = namespace(sublist=false) %}
    {%- for line in text.split("\n") %}
    {%- set head = line.lstrip().split(" ", 1)[0] %}
    {%- if line.lstrip()[:2] in ["- ", "* ", "+ "] and line != line.lstrip() %}
    {%- set ns.sublist = true %}
    {%- elif head[:-1].isdigit() and head[-1:] in [".", ")"] %}
    {%- set ns.sublist = true %}
    {%- endif %}
    {%- endfor %}
    {%- set text_has_sublist = ns.sublist %}
    {%- set ol_head = text.split(newline, 1)[0].split(" ", 1)[0] %}
    {%- set ol_first = ol_head[:-1].isdigit() and ol_head[-1:] in [".", ")"] %}
    {%- set bullet = ("-" ~ newline ~ "  ") if ol_first else "- " %}
    {%- if not text and issues_list %}
    {{- "- " ~ issues_list ~ newline }}
    {%- elif text and issues_list %}
    {%- if text_has_sublist %}
    {{- bullet ~ text ~ newline ~ newline ~ "  (" ~ issues_list ~ ")" ~ newline }}
    {%- else %}
    {{- bullet ~ text ~ newline ~ "  (" ~ issues_list ~ ")" ~ newline }}
    {%- endif %}
    {%- elif text %}
    {{- bullet ~ text ~ newline }}
    {%- endif %}
    {%- endfor %}
    {{- newline }}
    {%- if issues_by_category[section][category] and "]: " in issues_by_category[section][category][0] %}
    {%- for issue in issues_by_category[section][category] %}
    {{- issue ~ newline }}
    {%- endfor %}
    {{- newline }}
    {%- endif %}
    {%- if sections[section][category]|length == 0 %}
    {{- newline }}
    {{- "No significant changes." ~ newline * 2 }}
    {%- endif %}
    {%- endfor %}
    {%- else %}
    {{- "No significant changes." ~ newline * 2 }}
    {%- endif %}
    {%- endfor %}
    {{- newline -}}
