class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.14.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.14.0/apollinaire-v0.14.0-aarch64-apple-darwin.tar.gz"
      sha256 "3862c42110f9b72481f1c64e21c09d14d4edf0b95006140d310f389ae1c0c949"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.14.0/apollinaire-v0.14.0-x86_64-apple-darwin.tar.gz"
      sha256 "cdf1cf44cd2912051cc11281ef75db196cdc33eb3740ef411a3daac9d3ee35c0"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.14.0/apollinaire-v0.14.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "1e868a7ceeb4a7de621e1cb17709882013c949356c0e7b1ee3e70987ade2b834"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.14.0/apollinaire-v0.14.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "1b6c01809017cb7e2397cf61c9c3401aee29ee8218b4f2134803a0f959329710"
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
