class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.15.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.15.0/apollinaire-v0.15.0-aarch64-apple-darwin.tar.gz"
      sha256 "ccec9cad87be7c8b8d3f47d5e4995612806392efdc7c430d90549dda98c65d37"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.15.0/apollinaire-v0.15.0-x86_64-apple-darwin.tar.gz"
      sha256 "6702226eaaaf3f8138fe07fa7689d3aca69171b31b09a513e6431d06ead12cd2"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.15.0/apollinaire-v0.15.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "74d360d5b8879f5e5905a9dfd6cab9f8e90b9d3183e65331ad04334f73fc143a"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.15.0/apollinaire-v0.15.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "39dd083f55a000b21bc2e1d1932cab1153f0f9dfc9f0425fd1b3930372ce5fb3"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
