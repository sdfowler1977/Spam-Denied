set -eu
sdk=${TOOLS:-$PWD/../sdk}
bt="$sdk/android-15"
api="$sdk/android-35/android.jar"
mkdir -p out/classes out/app
cp=$(printf ':%s' "$sdk"/libs/*.jar)
java -jar "$sdk/ecj-3.38.0.jar" -encoding UTF-8 -proc:none -nowarn -1.8 -bootclasspath "$api:$bt/core-lambda-stubs.jar" -classpath "${cp:1}" -d out/classes android/*.java
java -cp "$sdk/r8.jar" com.android.tools.r8.D8 --min-api 29 --lib "$api" --output out/app out/classes/local/filter/*.class
"$bt/aapt" package -f -M AndroidManifest.xml -S res -I "$api" -F out/base.apk
source resources.sh
cd out
cp app/classes.dex .
for f in "$sdk"/dex/classes*.dex; do
 n=$(basename "$f" .dex);n=${n#classes};cp "$f" "classes$((${n:-1}+1)).dex"
done
zip -q -r base.apk classes*.dex lib
(cd resources && zip -qr ../base.apk .)
"$bt/zipalign" -f 4 base.apk aligned.apk
"$bt/apksigner" sign --ks "$KEYSTORE" --ks-pass env:KEYPASS --out Spam-Denied.apk aligned.apk
"$bt/apksigner" verify --verbose Spam-Denied.apk
"$bt/aapt" dump badging Spam-Denied.apk|head -10
