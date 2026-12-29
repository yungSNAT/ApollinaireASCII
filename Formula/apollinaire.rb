class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.18.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.18.0/apollinaire-v0.18.0-aarch64-apple-darwin.tar.gz"
      sha256 "faf81810194cd43fe9636b34dfece8a55f2db9675785e693151e109471c27137"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.18.0/apollinaire-v0.18.0-x86_64-apple-darwin.tar.gz"
      sha256 "78909e0da4715b5f2ac8d86e3eca2793513a242e3ba198fffc86179890af3211"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.18.0/apollinaire-v0.18.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "ccdef10088c571e6e632495ef112dfc7aee380c9ae9c99e3d5583b3a0aa5b5b8"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.18.0/apollinaire-v0.18.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "9f6a6b5d5b9f7b03227bf6456b9ecf9d585a5eab5c574d9af95e64d3a132c52c"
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
