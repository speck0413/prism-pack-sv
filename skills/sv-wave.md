# Waveforms

Never open a wave file or paste one: it is far too large for a prompt.

- Ask for a slice: `prism pack run sv wave-slice <signal> <from> <to>`. In this version it answers "unsupported"; then work from the log, the assertion name and the plan item.
- See the design's structure: `prism pack run sv hier` prints the instances and their ports from the elaborated design.
- A failure digest already names the file, the line, the test and the seed. Start there.
