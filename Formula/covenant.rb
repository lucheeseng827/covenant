# Generated for each release by .github/workflows/release.yml: do not edit it
# by hand. The next release writes it again.
class Covenant < Formula
  desc "Data-contract enforcement runtime: one contract, run at every boundary"
  homepage "https://github.com/lucheeseng827/covenant"
  version "0.3.0"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.3.0/covenant-aarch64-apple-darwin.tar.gz"
      sha256 "972ca53724d58cf6c8983de88b753907d10bad31b80cd0a05a16277c0ac81740"
    end
    on_intel do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.3.0/covenant-x86_64-apple-darwin.tar.gz"
      sha256 "8c960679e5965d33b2cb2a50a234f3f63d7f46605f8fd513e15ec245d531d0a5"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.3.0/covenant-aarch64-unknown-linux-musl.tar.gz"
      sha256 "16e0aae053203194356ce6eb3c316ff146da0cf82445a0f5afdea997856d7c4a"
    end
    on_intel do
      url "https://github.com/lucheeseng827/covenant/releases/download/v0.3.0/covenant-x86_64-unknown-linux-musl.tar.gz"
      sha256 "b80bdb6f7dd1ed3fcf248192a75c97810b5f25bb8405b1f550e3134edeaadcba"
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
