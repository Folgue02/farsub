# HTTP request files

Decided 2026-12-19, as part of the Spring Boot work, but for any HTTP API: requests are
written in `.http` (or `.rest`) files kept next to the code, sent from the editor, and the
response shows in a tab beside the file.

## The format

The common `.http` format, plain text:

```http
@host = http://localhost:8080

### List notes
GET {{host}}/notes?q=first

### Create a note
POST {{host}}/notes
Content-Type: application/json

{"title": "first", "body": "hello"}

### Delete it
DELETE {{host}}/notes/1
Authorization: Bearer {{$env API_TOKEN}}
```

- Requests are separated by lines starting with `###`; the text after it names the
  request. The first request needs no separator.
- A request is: its request line (`METHOD URL`, optionally followed by `HTTP/1.1`; no
  method means GET), header lines (`Name: value`) up to the first blank line, then the body
  up to the next `###`. Blank lines at the end of the body are dropped.
- Before the request line, lines starting with `#` or `//` are comments.
- `@name = value` lines define variables, used as `{{name}}` in the URL, headers and body
  of the requests after them; a later definition replaces an earlier one.
  `{{$env NAME}}` is the environment variable `NAME`. An undefined variable stops the
  request with a message naming it.
- A body line `< path` sends that file's contents instead (relative to the `.http` file).

## Sending

- **HTTP: Run Request** sends the request the caret is in. It's on Alt+Enter in the
  editor and in the Tools menu (greyed out outside `.http` files). Outside an `.http`
  file Alt+Enter says it's for `.http` files.
- In an `.http` file (decided 2026-12-19) it's also first in the editor's right-click
  menu, and right-click moves the caret to the click first, so it runs the request
  clicked on. It's listed in the command palette only while an `.http` file is the
  current tab; elsewhere it's left out of both rather than shown greyed out.
- The request runs in the background; the status bar shows "Sending GET /notes…".
  Redirects are followed; it gives up after 2 minutes.

## The response tab

- One response tab per `.http` file, opened in the group to the right of the file (like
  the side Markdown preview) and reused by every later request from that file. It's
  read-only and titled "Response · POST /notes".
- It shows the status line with the time taken and the size, the response headers (names in
  lowercase, as they arrive), a blank line, then the body. When the server sends no reason
  phrase (Tomcat, so Spring Boot, doesn't), the standard one is filled in:
  ```
  HTTP/1.1 201 Created  (38 ms, 52 B)
  content-type: application/json
  location: /notes/1

  {
    "id": 1,
    "title": "first"
  }
  ```
- JSON bodies are indented two spaces per level, keeping the keys in their order. Other
  text is shown as it is; binary bodies as "(binary, 1234 bytes)". Bodies over 50 MB aren't
  shown.
- 4xx and 5xx responses show like any other. When there is no response at all (connection
  refused, timeout, bad URL), the tab shows the error instead.
- The tab is highlighted as HTTP: status line, header names, and JSON-like bodies.
- The status bar says how it went: "POST /notes: 201 Created (38 ms)".
- The caret stays in the `.http` file, ready for the next request. Run Request from the
  response tab itself says to use it in the file.

## Highlighting

A bundled regex syntax (`runtime/syntaxes/HTTP.sublime-syntax`, language `http`) colours
`###` names as headings, comments, `@name =` definitions and `{{variables}}`, the method
and URL, header names, the status line, and JSON-like strings, numbers and keys.

## Checked

2026-12-19 against a Spring Boot app (notes-api): create, list, search, get, a 404, a 400
from validation, a 204 with no body, and the actuator's own JSON content type.
