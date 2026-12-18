#!/usr/bin/env bash
set -euo pipefail

work=/work
icu="$work/sources/icu-680f521746a3bd6a86f25f25ee50a62d88b489cf"
bootstrap="$work/sources/icu-5861e1fd52f1d7673eee38bc3c965aa18b336062"
cldr="$work/sources/cldr-37d524354422f46731db74f3bd6b3f46516c3ced"
converter="$icu/tools/cldr/cldr-to-icu"
production="$work/production"
resources="$work/resources"
icubuild="$work/icu-build"

python3 - <<'PY'
import hashlib
import json
from pathlib import Path
import tarfile

delivery = Path("/delivery")
destination = Path("/work/sources")
manifest = json.loads((delivery / "source-delivery.json").read_text(encoding="utf-8"))
expected = {
    "icu-73.2-source-tree.tar.gz": "9032f32c8edb43a7cd842f2c44349eb75756ee29c3a3d6a0bf2a01793a34b84c",
    "cldr-43.1-source-tree-without-iso6393-and-uts35.tar.gz": None,
    "icu-73.1-cldr-bootstrap-source-tree.tar.gz": "11e3d75119767e5a3a9a1ab1637f6e54e978da354cc0a2db230b65f7a9d72aac",
}
destination.mkdir()
for name, pinned in expected.items():
    entries = [item for item in manifest["files"] if item["file"] == name]
    if len(entries) != 1:
        raise SystemExit("Missing or duplicate manifest entry: " + name)
    with (delivery / name).open("rb") as stream:
        actual = hashlib.file_digest(stream, "sha256").hexdigest()
        size = stream.tell()
        if (actual != entries[0]["sha256"] or size != entries[0]["bytes"]
                or (pinned and actual != pinned)):
            raise SystemExit("Source archive verification failed: " + name)
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:gz") as archive:
            archive.extractall(destination, filter="data")
    print(f"{name}: {actual}", flush=True)
PY

if [[ -f /cldr.patch ]]; then
    sha256sum /cldr.patch
    patch --directory="$cldr" --strip=1 --batch --forward --fuzz=0 </cldr.patch
fi

# The local Maven repository includes freshly built artifacts. Copy only
# downloaded dependencies between the per-run repository and shared cache.
sync_downloads() {
    rsync -a --delay-updates \
        --exclude='/com/ibm/icu/icu4j-for-cldr/' \
        --exclude='/com/ibm/icu/utilities-for-cldr/' \
        --exclude='/org/unicode/cldr/cldr-api/' \
        --exclude='*.lastUpdated' --exclude='*.part' --exclude='*.part.lock' \
        "$1" "$2"
}

mkdir -p "$work/m2" /downloads/repository
exec 9>/downloads/cache.lock
flock --shared 9
sync_downloads /downloads/repository/ "$work/m2/"
flock --unlock 9

maven() {
    if [[ -v MAVEN_OFFLINE ]]; then
        # The converter resolves its freshly built CLDR API from a file: repository.
        set -- -o -Daether.offline.protocols=file "$@"
    fi
    mvn -B -ntp -Dmaven.repo.local="$work/m2" "$@"
}

export MAVEN_OPTS='-Xmx3g -Djava.awt.headless=true'
(cd "$bootstrap/icu4j" && ant -noinput releaseCLDR)
for artifact in icu4j utilities; do
    maven install:install-file -DgroupId=com.ibm.icu -DartifactId="$artifact-for-cldr" \
        -Dversion=73.1-release-73-1 -Dpackaging=jar -DgeneratePom=true \
        -Dfile="$bootstrap/icu4j/release_cldr/$artifact.jar"
done
(cd "$cldr/tools" && maven -pl cldr-code -am -DskipTests package)
(cd "$icu/tools/cldr/lib" && maven install:install-file \
    -Dproject.parent.relativePath= -DgroupId=org.unicode.cldr -DartifactId=cldr-api \
    -Dversion=0.1-SNAPSHOT -Dpackaging=jar -DgeneratePom=true -DlocalRepositoryPath=. \
    -Dfile="$cldr/tools/cldr-code/target/cldr-code.jar")
(cd "$converter" && maven -DskipTests package)
flock --exclusive 9
sync_downloads "$work/m2/" /downloads/repository/
flock --unlock 9
exec 9>&-

echo 'Generating CLDR production data'
CLDR_DIR="$cldr" "$JAVA_HOME/bin/java" -Xmx4g -jar "$cldr/tools/cldr-code/target/cldr-code.jar" \
    org.unicode.cldr.tool.GenerateProductionData -s "$cldr/common" -d "$production/common"

echo 'Converting CLDR data to ICU resources'
mkdir "$resources"
(cd "$converter" && CLDR_DIR="$production" CLDR_DATA_DIR="$production" \
    ANT_OPTS='-Xmx4g -Djava.awt.headless=true' ant -noinput -f build-icu-data.xml init-args convert-impl \
    -DcldrDir="$production" -DoutDir="$resources" -DdontGenCode=true)

# ICU's cldr-icu-readme.txt step 5e calls for restoring these two LSTM entries.
python3 - "$icu/icu4c/source/data/brkitr/root.txt" "$resources/brkitr/root.txt" <<'PY'
from pathlib import Path
import re
import sys

original, generated = map(Path, sys.argv[1:])
data = generated.read_text(encoding="utf-8")
block = re.search(r"(?ms)^    lstm\{\n.*?^    \}\n", original.read_text(encoding="utf-8"))
if not block or "Thai{" not in block[0] or "Mymr{" not in block[0]:
    raise SystemExit("Pinned ICU data does not contain the expected LSTM entries")
if "    lstm{" in data or not data.endswith("}\n"):
    raise SystemExit("Unexpected generated ICU break iterator root resource")
generated.write_text(data[:-2] + block[0] + "}\n", encoding="utf-8")
PY

test -s "$resources/locales/en.txt"
test -s "$production/common/main/en.xml"
if compgen -G "$icu/icu4c/source/data/in/icudt*.dat" >/dev/null; then
    echo 'Unexpected prebuilt ICU data archive in the pinned source tree' >&2
    exit 1
fi
cp -a "$resources/." "$icu/icu4c/source/data/"
mkdir "$icubuild"
(cd "$icubuild" && "$icu/icu4c/source/runConfigureICU" Linux \
    --disable-samples --disable-tests --with-data-packaging=archive && make -j"$BUILD_JOBS")

echo 'Checking the rebuilt ICU data package'
stage="$work/artifacts"
mkdir "$stage"
cp "$icubuild/data/out/icudt73l.dat" "$stage/"
export LD_LIBRARY_PATH="$icubuild/lib:$icubuild/stubdata"
export ICU_DATA="$stage"
"$icubuild/bin/icupkg" -l "$stage/icudt73l.dat" >"$work/icu-items.txt"
grep -Fx 'en.res' "$work/icu-items.txt"
grep -Fx 'brkitr/root.res' "$work/icu-items.txt"
"$icubuild/tools/icuinfo/icuinfo" 2>&1 | tee "$stage/icuinfo.txt"
grep -F 'ICU Initialization returned: U_ZERO_ERROR' "$stage/icuinfo.txt"

tar --sort=name --mtime='@0' --owner=0 --group=0 --numeric-owner \
    -czf "$stage/cldr-production.tar.gz" -C "$production" common
tar --sort=name --mtime='@0' --owner=0 --group=0 --numeric-owner \
    -czf "$stage/icu-resources.tar.gz" -C "$resources" .
(cd "$stage" && sha256sum cldr-production.tar.gz icu-resources.tar.gz icudt73l.dat icuinfo.txt >SHA256SUMS)
trap 'rm -rf -- /output/.artifacts' EXIT
cp -r "$stage" /output/.artifacts
if [[ -v OUTPUT_OWNER ]]; then
    chown -R "$OUTPUT_OWNER" /output/.artifacts
fi
mv /output/.artifacts /output/artifacts
trap - EXIT
