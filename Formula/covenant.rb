# Generated for each release by .github/workflows/release.yml: do not edit it
# by hand. The next release writes it again.
class Covenant < Formula
  desc "Data-contract enforcement runtime: one contract, run at every boundary"
  homepage "https://github.com/lucheeseng827/covenant"
  version "0.4.0"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.4.0/covenant-aarch64-apple-darwin.tar.gz"
      sha256 "df01aa2ad1283180c2e14154ef678f9850d8489f4303404fec46db79eda92f16"
    end
    on_intel do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.4.0/covenant-x86_64-apple-darwin.tar.gz"
      sha256 "a03f40676b0027d05fe8b8b4c5d4aa24a30c5ab0c50a128394b596410737d693"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.4.0/covenant-aarch64-unknown-linux-musl.tar.gz"
      sha256 "b17ab2db333a3923a0de68ae27e8710f5f6a3194a3a47221975d8e963c917a16"
    end
    on_intel do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.4.0/covenant-x86_64-unknown-linux-musl.tar.gz"
      sha256 "f78684a43ecbb2e7d498dcf38898f5b135c47f73141a81e292f425de705a09f1"
    end
  end

  def install
    bin.install "covenant"
  end

  test do
    assert_equal "covenant #{version}", shell_output("#{bin}/covenant --version").strip
    system bin/"covenant", "init", testpath/"orders.yaml"
    system bin/"covenant", "validate", testpath/"orders.yaml"
  end
end
