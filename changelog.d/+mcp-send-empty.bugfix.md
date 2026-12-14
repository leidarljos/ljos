An empty `ljos_send` or `ljos_reply` text is now an error result that names the field.
Before, an empty send answered with a policy label that read as success.
The check runs before the pack is asked, so no label is recorded.
