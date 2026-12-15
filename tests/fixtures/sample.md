---
title: LineLeaf sample
tags: [markdown, jsonl, desktop]
owner:
  name: David
  team: Tools
---

# Release notes

LineLeaf reads **Markdown** and *JSONL tables* the same way the web terminal does. It keeps
`every byte` you did not change, and links to [the table](table.jsonl) or [a heading](#math) work.

## Checklist

- Open a folder on the left
- Switch between **Read**, **Edit** and **Split**
  - Nested lists keep their own markers
- Changes are saved as you type

1. First
2. Second

> Quotes keep a quiet rule on the left and wrap long lines across the whole column without
> losing their indentation.

## Math

Inline math such as $e^{i\pi} + 1 = 0$ sits in the text, and display math gets a line of its own:

$$
\int_0^1 x^2 \, dx = \frac{1}{3}
$$

## Table

| Format   | Reader | Editor | Size limit |
| -------- | :----: | :----: | ---------: |
| Markdown | yes    | yes    | 512 KiB    |
| JSONL    | yes    | yes    | 5 MiB      |

## Diagram

```mermaid
flowchart LR
  A[Open file] --> B{Markdown?}
  B -->|yes| C[Reader]
  B -->|no| D[Table]
```

```rust
fn main() {
    println!("Hello from a code block");
}
```

---

Raw <b>HTML</b> stays text.
