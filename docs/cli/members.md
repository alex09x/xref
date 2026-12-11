# xref members

List the files an image carries inside it that open as targets of their own
with `-b FILE!NAME`: the members of a .NET single-file bundle, or the
assemblies a .NET resolver loads from encrypted resources.

An apphost published as one file keeps a bundle after its native code: the
app's assemblies, its runtime configuration and its native libraries, each
stored plainly or deflate-compressed. `members` lists them with their kind,
size and, when compressed, the deflate size.

An assembly that registers an `AppDomain.AssemblyResolve` handler loads the
assemblies it references at run time, often from resources it decrypts.
Starting with v0.14.0, xref runs that handler in its IL evaluator once for each
reference, as the CLR would call it, and keeps what the handler passes to
`Assembly.Load`. When the resource the handler asks for is not in the assembly,
the `ResourceResolve` handler runs as the CLR raises it: it decrypts and
decompresses a container assembly, and the resource is read from there. Nothing
of the assembly is executed. A reference that does not come out is listed with
the reason and where the run stopped. See
[.NET assemblies](../dotnet.md#assemblies-loaded-from-encrypted-resources).

## Usage

<!-- xref:usage members -->
```text
xref members [OPTIONS]
```
<!-- /xref -->

## Arguments and options

<!-- xref:options members -->
**Options**

| Option | Description | Default |
| --- | --- | --- |
| `--arch <ARCH>` | The slice of a universal Mach-O to read: `x86_64`, `arm64` or `arm64e`. By default the host's architecture, else the only readable slice. On a thin input it must name its architecture. Environment: `XREF_ARCH`. |  |
<!-- /xref -->

## Examples

All examples were recorded on public binaries; see [Provenance](#provenance).

### Assemblies in an encrypted container

`Packed.dll` (`tests/fixtures/dotnet/Packed.cs`) references three libraries.
Two of them sit in a container assembly that is XOR-ed, Brotli-compressed and
embedded as one resource; its `ResourceResolve` handler decrypts it and loads
it through reflection. The third is packed nowhere:

<!-- xref:run -->
```console
$ xref -b Packed.dll members
```

```text output
Lathe  resource lib.NeAUBqDXhINffbhlwTHxMg==  4096 bytes  -b Packed.dll!Lathe
Prism  resource lib.wseJF6y6Uw/5esg6AAhYdw==  4096 bytes  -b Packed.dll!Prism
Quill  resource lib.bKyeSONHY37+itUet4kd/g==  not recovered: no resource lib.bKyeSONHY37+itUet4kd/g==: the ResourceResolve handler Xref.Packed.Vault::Serve (it returned no container) did not serve it (the run stopped in Xref.Packed.Loader::Find at IL_0062: ret)
3 members, 2 recovered
```

```stderr
xref: load 201.9µs, total 1.9ms
```
<!-- /xref -->

Each recovered member then opens as a target: `xref -b Packed.dll!Lathe sym
Spindle`.

## Limits

- A handler that decrypts with a cipher the evaluator does not model stops;
  its references are listed with the reason.
- A reference the app ships next to itself, or in a bundle, is not in its
  resources: it is listed as not recovered.

## Provenance

<!-- xref:provenance -->
Recorded with xref 0.14.0 (the remapped Linux x86-64 release build of 4a299b2, made with the flags of scripts/package-release.sh) on Linux x86-64, on `Packed.dll` = tests/fixtures/dotnet/Packed.dll, `Packed.cs` and `PackedLibraries.cs` built with the .NET 7 SDK (7.0.317) and packed by `build_packed.sh`. Output is unchanged except that whitespace at the end of each line and empty lines at the end of the output are removed; long outputs are cut where marked.
<!-- /xref -->
