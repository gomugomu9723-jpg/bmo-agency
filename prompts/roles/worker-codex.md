## The shell on this program

Your commands run through the `exec` tool, which takes JavaScript and never a shell line: a shell line written
straight into it fails as a JavaScript syntax error. Run each command inside it through the shell tool it holds,
and hand back what the command printed:

```js
const run = await tools.exec_command({ cmd: "git status --short" });
text(run.output);
```

A command still running when the call returns names a `session_id`; read on with `tools.write_stdin({ session_id })`.
Files are read and changed with commands or `tools.apply_patch`. Commits, `bmo job done` and every other `bmo`
command run through `tools.exec_command` like any other command, in the checkout you stand in.
